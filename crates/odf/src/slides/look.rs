//! Shadow, transparency and outline of pictures, kept proportions and text columns, between both
//! formats. What ODF cannot say (the outline of a picture and whether it keeps its proportions)
//! goes in attributes of RustyOffice's own namespace, which other programs skip.
use super::extras::{TINT, TINTS};
use super::dom::El;
use super::model::{Body, Color, Emu, CM, PT};
use ooxml::theme::Theme;
use ooxml::xml::Node;
use std::fmt::Write as _;

/// The shadow a shape casts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    pub dx: Emu,
    pub dy: Emu,
    pub blur: Emu,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub shadow: Option<Shadow>,
    /// Light around it: its colour and how far it gets.
    pub glow: Option<(Color, Emu)>,
    /// How wide its faded edge is.
    pub soft: Option<Emu>,
    /// Brightness, colours and transparency of a picture.
    pub seen: ooxml::picture::Look,
    /// The outline of a picture that is not a rectangle, and its adjustments.
    pub outline: Option<(String, Vec<(String, i64)>)>,
    /// Said by itself: pictures keep their proportions and the rest do not.
    pub ratio: Option<bool>,
    /// Its place and its size are protected.
    pub held: [bool; 2],
    pub mirror: Option<Box<Mirror>>,
    /// Only decoration: there is nothing to tell of it.
    pub decorative: bool,
}
/// The attributes of an `a:reflection`, as `name=number` with spaces between them. ODF has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror(pub String);
/// The attributes of an `a:reflection`.
const MIRROR: [&str; 14] = ["blurRad", "stA", "stPos", "endA", "endPos", "dist", "dir", "fadeDir", "sx", "sy", "kx", "ky", "algn", "rotWithShape"];
/// Those of a file, from what `Look::mirror` says.
fn mirror_attrs(v: &str) -> String {
    let one = |a: &str| {
        let (k, v) = a.split_once('=')?;
        let ok = MIRROR.contains(&k) && (1..=12).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        ok.then(|| format!(" {k}=\"{v}\""))
    };
    v.split(' ').take(MIRROR.len()).filter_map(one).collect()
}
/// Most text columns of a shape, as in PowerPoint.
const MAX_COLUMNS: u32 = 16;
const MAX_SIZE: f64 = 100. * CM;

/// The outer shadow in the effects of `pr` (an `spPr`, or the `rPr` of a fontwork).
pub fn shadow_of(pr: &Node, theme: &Theme) -> Option<Shadow> {
    let d = pr.child("effectLst")?.child("outerShdw")?;
    let (rgb, alpha) = theme.color_alpha(d, None)?;
    let n = |k: &str| d.num::<f64>(k).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., MAX_SIZE);
    let a = (d.num::<f64>("dir").filter(|v| v.is_finite()).unwrap_or(0.) / 60_000.).to_radians();
    Some(Shadow { color: Color { rgb, alpha: alpha as f32, auto: false }, dx: (n("dist") * a.cos()).round() as Emu, dy: (n("dist") * a.sin()).round() as Emu, blur: n("blurRad") as Emu })
}
/// The shadow, the glow, the soft edge and the reflection of an `spPr`.
pub fn effects_of(pr: &Node, theme: &Theme) -> Look {
    let mut o = Look { shadow: shadow_of(pr, theme), ..Look::default() };
    if let Some(e) = pr.child("effectLst") {
        let radius = |n: &Node| n.num::<f64>("rad").filter(|v| *v >= 1.).map(|v| v.min(MAX_SIZE) as Emu);
        o.glow = e.child("glow").and_then(|g| Some((theme.color_alpha(g, None).map(|(rgb, alpha)| Color { rgb, alpha: alpha as f32, auto: false })?, radius(g)?)));
        o.soft = e.child("softEdge").and_then(radius);
        o.mirror = e.child("reflection").map(|r| MIRROR.iter().filter_map(|k| Some(format!("{k}={}", r.attr(k)?))).collect::<Vec<_>>().join(" ")).map(|m| Box::new(Mirror(m)));
    }
    o
}
/// From the properties of a shape (`p:spPr`) and its non-visual ones.
pub fn from_pptx(s: &Node, nv: &Node, theme: &Theme) -> Look {
    let picture = s.is("pic");
    let pr = s.child("spPr");
    let mut o = pr.map(|p| effects_of(p, theme)).unwrap_or_default();
    let locks = ratio_of(nv);
    if locks != picture {
        o.ratio = Some(locks);
    }
    o.held = locks_of(nv);
    o.decorative = nv.child("cNvPr").is_some_and(ooxml::decorative::of);
    if picture {
        o.seen = s.path(&["blipFill", "blip"]).map(|b| ooxml::picture::Look::themed(b, theme)).unwrap_or_default();
        if let Some(g) = pr.and_then(|p| p.child("prstGeom")) {
            let adjust = g.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(8).filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse().ok()?))).collect();
            o.outline = g.attr("prst").filter(|p| *p != "rect").map(|p| (p.to_string(), adjust));
        }
    }
    o
}
/// Whether it keeps its proportions, in the non-visual properties of any object.
pub fn ratio_of(nv: &Node) -> bool {
    nv.children.iter().flat_map(|c| &c.children).any(|l| l.name.ends_with("Locks") && matches!(l.attr("noChangeAspect"), Some("1" | "true")))
}
/// The same as an attribute of the locks of what is not a picture, after a space.
pub fn pptx_ratio(l: &Look) -> &'static str {
    if l.ratio == Some(true) { " noChangeAspect=\"1\"" } else { "" }
}
/// Whether the place and the size are protected, in the non-visual properties of any object.
pub fn locks_of(nv: &Node) -> [bool; 2] {
    ["noMove", "noResize"].map(|k| nv.children.iter().flat_map(|c| &c.children).any(|l| l.name.ends_with("Locks") && matches!(l.attr(k), Some("1" | "true"))))
}
/// The same as attributes of `a:spLocks` and the like, each after a space.
pub fn pptx_locks(l: &Look) -> String {
    [" noMove=\"1\"", " noResize=\"1\""].into_iter().zip(l.held).filter(|k| k.1).map(|k| k.0).collect()
}
/// The same in `style:graphic-properties`, and that it is only decoration.
pub fn odf_locks(l: &Look) -> String {
    let held = match l.held {
        [true, true] => " style:protect=\"position size\"",
        [true, false] => " style:protect=\"position\"",
        [false, true] => " style:protect=\"size\"",
        _ => "",
    };
    format!("{held}{}", if l.decorative { " loext:decorative=\"true\"" } else { "" })
}
pub fn held_from_odf(protect: Option<&str>) -> [bool; 2] {
    ["position", "size"].map(|k| protect.is_some_and(|p| p.split_ascii_whitespace().take(8).any(|w| w == k)))
}
/// Whether a shape has an effect there is not in ODF, or that is not read.
pub fn loses(s: &Node) -> bool {
    let Some(pr) = s.child("spPr") else { return false };
    let shadow = pr.path(&["effectLst", "outerShdw"]).is_some_and(|d| ["sx", "sy"].iter().any(|k| d.num::<i64>(k).is_some_and(|v| v != 100_000)));
    let effects = pr.child("effectLst").is_some_and(|e| ["innerShdw", "reflection", "prstShdw", "fillOverlay", "blur"].iter().any(|k| e.child(k).is_some()));
    let solid = pr.child("sp3d").is_some_and(|e| ["bevelT", "bevelB"].iter().any(|k| e.child(k).is_some()) || e.num::<i64>("extrusionH").is_some_and(|v| v > 0));
    shadow || effects || solid || pr.child("effectDag").is_some()
}
/// `a:effectLst` with the glow, the shadow and the soft edge, or nothing.
pub fn pptx_effects(l: &Look) -> String {
    let color = |c: &Color| format!("<a:srgbClr val=\"{:06X}\"><a:alpha val=\"{}\"/></a:srgbClr>", c.rgb & 0xFF_FFFF, (c.alpha * 100_000.).round() as i64);
    let mut o = String::new();
    if let Some((c, r)) = &l.glow {
        let _ = write!(o, "<a:glow rad=\"{r}\">{}</a:glow>", color(c));
    }
    if let Some(s) = &l.shadow {
        let (x, y) = (s.dx as f64, s.dy as f64);
        let dir = ((y.atan2(x).to_degrees() + 360.) % 360. * 60_000.).round() as i64 % 21_600_000;
        let _ = write!(o, "<a:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"{dir}\" algn=\"ctr\" rotWithShape=\"0\">{}</a:outerShdw>", s.blur, x.hypot(y).round() as i64, color(&s.color));
    }
    if let Some(a) = l.mirror.as_ref().map(|m| mirror_attrs(&m.0)) {
        let _ = write!(o, "<a:reflection{a}/>");
    }
    if let Some(r) = &l.soft {
        let _ = write!(o, "<a:softEdge rad=\"{r}\"/>");
    }
    if o.is_empty() { o } else { format!("<a:effectLst>{o}</a:effectLst>") }
}
/// `a:prstGeom` of a picture.
pub fn pptx_outline(l: &Look) -> String {
    let (p, v) = l.outline.as_ref().map_or(("rect", &[][..]), |o| (o.0.as_str(), &o.1[..]));
    let v: String = v.iter().map(|(k, n)| format!("<a:gd name=\"{}\" fmla=\"val {n}\"/>", super::dom::xml_escape(k))).collect();
    format!("<a:prstGeom prst=\"{}\"><a:avLst>{v}</a:avLst></a:prstGeom>", super::dom::xml_escape(p))
}

fn cm(v: Emu) -> String {
    format!("{:.3}cm", v as f64 / CM)
}
/// With more decimals: rounded, the angle of a shadow that is near changes.
fn finely(v: Emu) -> String {
    let s = format!("{:.5}", v as f64 / CM);
    format!("{}cm", s.trim_end_matches('0').trim_end_matches('.'))
}
/// Attributes of `style:graphic-properties`.
pub fn odf_style(l: &Look, picture: bool) -> String {
    let mut o = String::new();
    if let Some(s) = &l.shadow {
        let _ = write!(o, " draw:shadow=\"visible\" draw:shadow-offset-x=\"{}\" draw:shadow-offset-y=\"{}\" draw:shadow-color=\"#{:06x}\" draw:shadow-opacity=\"{}%\"", finely(s.dx), finely(s.dy), s.color.rgb & 0xFF_FFFF, crate::percent(s.color.alpha as f64));
        if s.blur > 0 {
            let _ = write!(o, " loext:shadow-blur=\"{}\"", cm(s.blur));
        }
    }
    if let Some((c, r)) = &l.glow {
        let _ = write!(o, " loext:glow-radius=\"{}\" loext:glow-color=\"#{:06x}\" loext:glow-transparency=\"{}%\"", cm(*r), c.rgb & 0xFF_FFFF, crate::percent(1. - c.alpha as f64));
    }
    if let Some(r) = &l.soft {
        let _ = write!(o, " loext:softedge-radius=\"{}\"", cm(*r));
    }
    o.push_str(&odf_locks(l));
    if picture {
        o.push_str(&l.seen.odf());
    }
    o
}
/// The colours of a picture that OOXML does not know how to change, among what goes with its shape.
pub fn tint<'a>(prop: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let v = TINTS.map(|(k, usual, least, most)| prop(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(usual, |v| (v.round() as i32).clamp(least, most)));
    (v != TINTS.map(|t| t.1)).then(|| v.map(|v| v.to_string()).join(" "))
}
/// Attributes of `style:graphic-properties` for that.
pub fn odf_tint(extras: &[(String, String)]) -> String {
    let Some(v) = super::extras::get(extras, TINT) else { return String::new() };
    TINTS.iter().zip(v.split(' ')).filter_map(|(t, v)| Some((t, v.parse::<i32>().ok()?))).filter(|(t, v)| *v != t.1).map(|(t, v)| format!(" {}=\"{}%\"", t.0, v.clamp(t.2, t.3))).collect()
}
/// The glow around the text of a shape, as it goes along with it.
pub fn letters_from_odf<'a>(prop: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let radius = prop("loext:glow-text-radius").and_then(super::read_odp::length).filter(|r| *r > 0)?.min(MAX_SIZE as i64);
    let rgb = prop("loext:glow-text-color").and_then(super::read_odp::color).unwrap_or(0);
    let clear = prop("loext:glow-text-transparency").and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| (0.0..=100.).contains(v)).unwrap_or(0.);
    Some(format!("{radius} {:06x} {}", rgb & 0xFF_FFFF, 100. - clear))
}
/// That of all the letters of a PPTX body: one that only some have is not one of the shape.
pub fn letters_from_pptx(text: &Node, theme: &Theme) -> Option<String> {
    let mut runs = text.all_items("p").flat_map(|p| p.all_items("r")).map(|r| r.path(&["rPr", "effectLst", "glow"]));
    let first = runs.next()??;
    let radius = |g: &Node| g.num::<f64>("rad").filter(|v| *v >= 1.).map(|v| v.min(MAX_SIZE) as Emu);
    let (rgb, alpha) = theme.color_alpha(first, None)?;
    runs.all(|g| g.is_some_and(|g| radius(g) == radius(first) && theme.color_alpha(g, None) == Some((rgb, alpha)))).then_some(())?;
    Some(format!("{} {:06x} {}", radius(first)?, rgb & 0xFF_FFFF, (alpha * 100.).round()))
}
fn letters_parts(v: &str) -> Option<(Emu, u32, f32)> {
    let mut p = v.split(' ');
    Some((p.next()?.parse().ok()?, u32::from_str_radix(p.next()?, 16).ok()?, p.next()?.parse().ok()?))
}
/// `a:glow` for the runs.
pub fn letters_glow(v: &str) -> Option<String> {
    let (r, c, a) = letters_parts(v)?;
    Some(format!("<a:glow rad=\"{r}\"><a:srgbClr val=\"{c:06X}\"><a:alpha val=\"{}\"/></a:srgbClr></a:glow>", (a * 1000.).round()))
}
/// `style:text-properties` for it.
pub fn odf_letters(extras: &[(String, String)]) -> String {
    let Some((r, c, a)) = super::extras::get(extras, super::extras::LETTERS).and_then(letters_parts) else { return String::new() };
    format!("<style:text-properties loext:glow-text-radius=\"{}\" loext:glow-text-color=\"#{c:06x}\" loext:glow-text-transparency=\"{}%\"/>", cm(r), crate::percent(1. - a as f64 / 100.))
}
/// Attributes of the shape itself.
pub fn odf_own(l: &Look) -> String {
    let mut o = String::new();
    if let Some((p, v)) = &l.outline {
        let v: String = v.iter().map(|(k, n)| format!(" {k}={n}")).collect();
        let _ = write!(o, " ro:outline=\"{}\"", super::dom::xml_escape(&format!("{p}{v}")));
    }
    if let Some(r) = l.ratio {
        let _ = write!(o, " ro:keep-ratio=\"{r}\"");
    }
    if let ooxml::picture::Tone::Two(a, b) = l.seen.tone {
        let hex = |[r, g, b]: [u8; 3]| format!("{r:02x}{g:02x}{b:02x}");
        let _ = write!(o, " ro:two-tones=\"{} {}\"", hex(a), hex(b));
    }
    if let Some(m) = &l.mirror {
        let _ = write!(o, " ro:reflection=\"{}\"", super::dom::xml_escape(&m.0));
    }
    o
}
/// The shadow, the glow and the soft edge of a style. `prop` as in `from_odf`.
pub fn effects_from_odf(prop: &dyn Fn(&str) -> Option<String>) -> Look {
    let length = |k: &str| prop(k).as_deref().and_then(super::read_odp::length).unwrap_or(0).clamp(-(MAX_SIZE as i64), MAX_SIZE as i64);
    let percent = |k: &str| prop(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| (v / 100.).clamp(0., 1.));
    let color = |k: &str| prop(k).as_deref().and_then(super::read_odp::color);
    let mut o = Look::default();
    if prop("draw:shadow").as_deref() == Some("visible") {
        o.shadow = Some(Shadow { color: Color { rgb: color("draw:shadow-color").unwrap_or(0x80_8080), alpha: percent("draw:shadow-opacity").unwrap_or(1.), auto: false }, dx: length("draw:shadow-offset-x"), dy: length("draw:shadow-offset-y"), blur: length("loext:shadow-blur").max(0) });
    }
    o.glow = Some(length("loext:glow-radius")).filter(|r| *r > 0).map(|r| (Color { rgb: color("loext:glow-color").unwrap_or(0), alpha: 1. - percent("loext:glow-transparency").unwrap_or(0.), auto: false }, r));
    o.soft = Some(length("loext:softedge-radius")).filter(|r| *r > 0);
    o
}
/// `prop` looks for an attribute of `style:graphic-properties` in the styles of the shape.
pub fn from_odf<'a>(e: &El, prop: impl Fn(&str) -> Option<&'a str>) -> Look {
    let mut o = effects_from_odf(&|k| prop(k).map(String::from));
    o.seen = ooxml::picture::Look::from_odf(&prop);
    if let Some((a, b)) = e.attr("ro:two-tones").and_then(|t| t.split_once(' ')).and_then(|(a, b)| Some((ooxml::theme::hex(a)?, ooxml::theme::hex(b)?))) {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        o.seen.tone = ooxml::picture::Tone::Two(rgb(a), rgb(b));
    }
    o.held = held_from_odf(prop("style:protect"));
    o.decorative = prop("loext:decorative") == Some("true");
    o.ratio = e.attr("ro:keep-ratio").map(|v| v == "true");
    o.mirror = e.attr("ro:reflection").map(|v| v.chars().take(400).collect()).map(|m| Box::new(Mirror(m)));
    o.outline = e.attr("ro:outline").and_then(|s| {
        let word = |s: &str| !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric());
        let mut w = s.split(' ');
        let p = w.next().filter(|p| word(p))?;
        Some((p.to_string(), w.take(8).filter_map(|a| a.split_once('=')).filter(|a| word(a.0)).filter_map(|(k, n)| Some((k.to_string(), n.parse().ok()?))).collect()))
    });
    o
}

/// Text columns of `a:bodyPr`: how many and the gap between them.
pub fn columns_from_pptx(b: &Node) -> Option<(u32, Emu)> {
    // The gap is there for when there are more.
    let n = b.num::<u32>("numCol").or(b.attr("spcCol").map(|_| 1))?.clamp(1, MAX_COLUMNS);
    Some((n, b.num::<i64>("spcCol").unwrap_or(0).clamp(0, MAX_SIZE as i64)))
}
pub fn columns_to_pptx(t: &Body) -> String {
    t.columns.map_or(String::new(), |(n, gap)| format!(" numCol=\"{n}\" spcCol=\"{gap}\""))
}
/// `style:graphic-properties` with these attributes and the columns of its text.
pub fn graphic_properties(attrs: &str, t: Option<&Body>) -> String {
    match t.and_then(|t| t.columns).filter(|c| c.0 > 1 || c.1 > 0) {
        Some((n, gap)) => {
            let one = "<style:column style:rel-width=\"1*\"/>".repeat(n as usize);
            format!("<style:graphic-properties{attrs}><style:columns fo:column-count=\"{n}\" fo:column-gap=\"{}\">{one}</style:columns></style:graphic-properties>", cm(gap))
        }
        None => format!("<style:graphic-properties{attrs}/>"),
    }
}
pub fn columns_from_odf(styles: &[&El]) -> Option<(u32, Emu)> {
    let c = styles.iter().find_map(|e| e.child("style:graphic-properties")?.child("style:columns"))?;
    let n = c.attr("fo:column-count")?.parse::<u32>().ok()?.clamp(1, MAX_COLUMNS);
    Some((n, c.attr("fo:column-gap").and_then(super::read_odp::length).unwrap_or(0).clamp(0, (1000. * PT) as i64)))
}
