//! Object animations of a slide, between PPTX (`p:timing`) and ODP (SMIL `anim:` nodes): the
//! main sequence and the sequences started by a click on a shape (triggers). An effect is kept as
//! what it does (its behaviours: masks, movements, colours…) and the preset it comes from, with its
//! start, delay, repeats, text by words or letters and sound, on a whole shape or on one paragraph
//! of its text. A behaviour the other format cannot say is left out, with a warning.
use ooxml::light_sort::LightSort as _;
use super::dom::{xml_escape, El};
use names::Class;
use ooxml::xml::Node;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

mod names;

/// At most this many effects per slide.
const MAX: usize = 2000;
/// At most this many behaviours per effect, and values in one of them.
const MAX_ACTS: usize = 200;
const MAX_KEYS: usize = 1000;
/// Longest delay or duration kept, in milliseconds.
const MAX_MS: u32 = 600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Start {
    #[default]
    Click,
    With,
    After,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Repeat {
    #[default]
    Once,
    Times(f64),
    Forever,
}
/// When something starts and how it goes.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Clock {
    begin: u32,
    /// `None` lasts until the slide ends.
    dur: Option<u32>,
    accel: f64,
    decel: f64,
    auto_rev: bool,
    repeat: Repeat,
    /// Ends with the next click.
    until_click: bool,
    /// Keeps what it did when it ends (`Some(false)`: takes it back).
    hold: Option<bool>,
}
#[derive(Clone, Debug, PartialEq)]
enum What {
    /// Attribute (LibreOffice's name) and value.
    Set(&'static str, String),
    Change { attr: &'static str, keys: Vec<(f64, String)>, formula: Option<String>, discrete: bool, from: Option<String>, to: Option<String>, by: Option<String>, sum: bool },
    Color { attr: &'static str, from: Option<u32>, to: Option<u32>, by: Option<[f64; 3]>, hsl: bool, counter: bool },
    /// Degrees.
    Turn { from: Option<f64>, to: Option<f64>, by: Option<f64> },
    Scale { from: Option<(f64, f64)>, to: Option<(f64, f64)>, by: Option<(f64, f64)> },
    Motion(String),
    /// Type, subtype and direction of LibreOffice, and whether it hides.
    Mask(String, String, bool, bool),
    /// An order to a clip, as LibreOffice names it.
    Call(&'static str),
}
#[derive(Clone, Debug, PartialEq)]
struct Act {
    clock: Clock,
    what: What,
    /// Points `(time, progress)` of its pace.
    splines: Vec<(f64, f64)>,
    /// Only the text of the shape.
    text: bool,
}
/// Words or letters, one after another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ByText {
    letters: bool,
    gap_ms: f64,
}
/// What becomes of the shape after its effect.
#[derive(Clone, Copy, Debug, PartialEq)]
struct After {
    /// It takes this colour; `None`: it is hidden.
    dim: Option<u32>,
    /// With the next click, and not as soon as the effect ends.
    next: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Anim {
    /// Model id of the shape (`Shape::id`).
    pub target: u32,
    class: Class,
    /// PowerPoint's number and option.
    preset: u32,
    sub: u32,
    pub start: Start,
    clock: Clock,
    /// When its group starts within the click, in milliseconds.
    group_ms: u32,
    text: Option<ByText>,
    acts: Vec<Act>,
    /// The sound it starts with, among the presentation's media, and its name.
    sound: Option<(usize, String)>,
    after: Option<After>,
    /// Only this paragraph of the shape's text.
    pub para: Option<u32>,
    /// Model id of the shape whose click starts it, if it is not in the main sequence.
    pub trigger: Option<u32>,
}
impl Anim {
    /// How long one pass takes, in milliseconds.
    fn dur_ms(&self) -> u32 {
        self.acts.iter().map(|a| a.clock.begin.saturating_add(a.clock.dur.unwrap_or(0).saturating_mul(1 + a.clock.auto_rev as u32))).max().unwrap_or(0).min(MAX_MS)
    }
}

fn ms(v: f64) -> u32 {
    v.clamp(0., MAX_MS as f64) as u32
}
fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}
/// A number as short as it can be, to four decimals.
fn short(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
/// Points of a pace: `0, 0; .2, .5; 1, 1`.
fn splines(s: &str) -> Vec<(f64, f64)> {
    s.split(';').take(100).filter_map(|p| p.split_once(',')).filter_map(|(a, b)| Some((number(a)?.clamp(0., 1.), number(b)?.clamp(0., 1.)))).collect()
}
fn splines_text(v: &[(f64, f64)]) -> String {
    v.iter().map(|p| format!("{},{}", short(p.0), short(p.1))).collect::<Vec<_>>().join(";")
}
fn is_color(attr: &str) -> bool {
    matches!(attr, "color" | "fill-color" | "stroke-color")
}
fn hex(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#')?;
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

// ---------- PPTX ----------

/// What the reader of a file gives: colours by their element, and embedded sounds.
pub trait Source {
    fn color(&mut self, n: &Node) -> Option<u32>;
    fn sound(&mut self, rel: &str, name: &str) -> Option<usize>;
}

fn pptx_clock(c: &Node) -> Clock {
    let part = |k: &str| c.num::<f64>(k).map_or(0., |v| (v / 100_000.).clamp(0., 1.));
    Clock {
        begin: c.path(&["stCondLst", "cond"]).and_then(|c| c.num::<f64>("delay")).map_or(0, ms),
        dur: match c.attr("dur") {
            Some("indefinite") => None,
            d => Some(d.and_then(number).map_or(0, ms)),
        },
        accel: part("accel"),
        decel: part("decel"),
        auto_rev: matches!(c.attr("autoRev"), Some("1" | "true")),
        repeat: match c.attr("repeatCount") {
            Some("indefinite") => Repeat::Forever,
            Some(n) => number(n).filter(|n| *n > 0. && *n != 1000.).map_or(Repeat::Once, |n| Repeat::Times((n / 1000.).min(10_000.))),
            None => Repeat::Once,
        },
        until_click: c.child("endCondLst").is_some_and(|l| l.all_items("cond").any(|x| x.attr("evt") == Some("onNext"))),
        hold: match c.attr("fill") {
            Some("remove") => Some(false),
            Some(_) => Some(true),
            None => None,
        },
    }
}
/// Percentages of a scale.
fn point(n: &Node, k: &str) -> Option<(f64, f64)> {
    let e = n.child(k)?;
    Some((e.num::<f64>("x")? / 100_000., e.num::<f64>("y")? / 100_000.))
}
/// A value of PowerPoint for an attribute, as LibreOffice writes it.
fn value(attr: &str, v: &str) -> String {
    match (attr, v) {
        ("text-underline", "true" | "1") | ("stroke", "true" | "1") => "solid".into(),
        ("text-underline", "false" | "0") | ("stroke", "false" | "0") => "none".into(),
        // PowerPoint says how many times bigger; a size in points is never that small.
        ("font-size", v) if number(v).is_some_and(|v| v <= 10.) => format!("{}%", short(number(v).unwrap_or(1.) * 100.)),
        ("font-size", v) if number(v).is_some() => format!("{v}pt"),
        ("font-family" | "font-weight" | "font-style" | "visibility", v) => v.into(),
        (_, v) => names::expression(v),
    }
}
fn pptx_value(attr: &str, v: &str) -> String {
    match (attr, v) {
        ("text-underline" | "stroke", "none") => "false".into(),
        ("text-underline" | "stroke", _) => "true".into(),
        ("font-size", v) if v.ends_with('%') => number(v.trim_end_matches('%')).map_or(v.into(), |n| short(n / 100.)),
        ("font-size", v) => v.strip_suffix("pt").unwrap_or(v).into(),
        ("font-family" | "font-weight" | "font-style" | "visibility", v) => v.into(),
        (_, v) => names::pptx_expression(v),
    }
}
/// The value of a `p:to` or a `p:val`.
fn pptx_read(attr: &str, n: &Node, src: &mut dyn Source) -> Option<String> {
    if let Some(c) = n.child("clrVal") {
        return src.color(c).map(|c| format!("#{c:06x}"));
    }
    n.children.iter().find_map(|e| e.attr("val")).map(|v| value(attr, v))
}
/// A behaviour; `Err(true)` if something was lost, `Err(false)` if it did not matter.
fn pptx_act(e: &Node, src: &mut dyn Source) -> Result<Act, bool> {
    let b = e.child("cBhvr").ok_or(true)?;
    let c = b.child("cTn").ok_or(true)?;
    let attr = || {
        let n = b.child("attrNameLst").and_then(|l| l.child("attrName")).map(|a| a.text.to_string()).unwrap_or_default();
        names::attr(n.trim()).ok_or(!names::needless(n.trim()))
    };
    let own = |k: &str, a: &str| e.attr(k).map(|v| value(a, v));
    let what = match &*e.name {
        "set" => {
            let a = attr()?;
            What::Set(a, e.child("to").and_then(|t| pptx_read(a, t, src)).ok_or(true)?)
        }
        "anim" => {
            let a = attr()?;
            let mut formula = None;
            let mut keys = vec![];
            for t in e.child("tavLst").into_iter().flat_map(|l| l.all_items("tav")).take(MAX_KEYS) {
                formula = formula.or(t.attr("fmla").filter(|f| !f.is_empty()).map(names::expression));
                let Some(v) = t.child("val").and_then(|v| pptx_read(a, v, src)) else { continue };
                keys.push((t.num::<f64>("tm").map_or(0., |t| (t / 100_000.).clamp(0., 1.)), v));
            }
            What::Change { attr: a, keys, formula, discrete: e.attr("calcmode") == Some("discrete"), from: own("from", a), to: own("to", a), by: own("by", a), sum: b.attr("additive") == Some("sum") }
        }
        "animClr" => {
            let by = e.child("by").and_then(|b| b.child("hsl")).map(|h| {
                let n = |k: &str| h.num::<f64>(k).unwrap_or(0.);
                [n("h") / 60_000., n("s") / 1000., n("l") / 1000.]
            });
            let mut c = |k: &str| e.child(k).and_then(|x| src.color(x));
            let (from, to) = (c("from"), c("to"));
            if to.is_none() && by.is_none() {
                return Err(true);
            }
            What::Color { attr: attr()?, from, to, by, hsl: e.attr("clrSpc") == Some("hsl"), counter: e.attr("dir") == Some("ccw") }
        }
        "animRot" => {
            let d = |k: &str| e.num::<f64>(k).map(|v| v / 60_000.);
            What::Turn { from: d("from"), to: d("to"), by: d("by") }
        }
        "animScale" => What::Scale { from: point(e, "from"), to: point(e, "to"), by: point(e, "by") },
        "animMotion" => {
            let d = e.attr("path").ok_or(true)?.trim();
            What::Motion(d.strip_suffix(['E', 'e']).unwrap_or(d).trim().chars().take(100_000).collect())
        }
        "animEffect" => {
            let f = e.attr("filter").unwrap_or("");
            // The picture's transparency goes with the `style.opacity` next to it.
            if f == "image" {
                return Err(false);
            }
            let (k, s, r) = names::wipe(f).ok_or(true)?;
            What::Mask(k.into(), s.into(), r, e.attr("transition") == Some("out"))
        }
        "cmd" => What::Call(e.attr("cmd").and_then(names::call).ok_or(true)?),
        _ => return Err(true),
    };
    Ok(Act { clock: pptx_clock(c), what, splines: c.attr("tmFilter").map(splines).unwrap_or_default(), text: b.attr("override") == Some("childStyle") })
}
/// What a behaviour of a `subTnLst` makes of the shape after its effect.
fn pptx_after(e: &Node, src: &mut dyn Source) -> Option<After> {
    let b = e.child("cBhvr")?;
    let dim = match &*e.name {
        "animClr" => Some(src.color(e.child("to")?)?),
        "set" => {
            let what = b.path(&["attrNameLst", "attrName"]).map(|a| a.text.trim().to_string());
            let to = e.child("to")?.children.first()?.attr("val");
            if what.as_deref() != Some("style.visibility") || to != Some("hidden") {
                return None;
            }
            None
        }
        _ => return None,
    };
    Some(After { dim, next: b.child("cTn").and_then(|c| c.attr("masterRel")) == Some("nextClick") })
}
/// The effects of a PowerPoint slide (main sequence, then triggers); the flag says something was
/// left out.
pub fn from_pptx(sld: &Node, src: &mut dyn Source) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut lost = false;
    let Some(t) = sld.child("timing") else { return (v, lost) };
    // (trigger, list) of each sequence: the main one first.
    let mut seqs: Vec<(Option<u32>, &Node)> = vec![];
    let mut others = vec![];
    t.walk(&mut |e| {
        if !e.is("seq") {
            return;
        }
        let Some(c) = e.child("cTn") else { return };
        match c.attr("nodeType") {
            Some("mainSeq") => seqs.extend(c.child("childTnLst").map(|l| (None, l))),
            Some("interactiveSeq") => {
                let trig = c.child("stCondLst").and_then(|l| l.all_items("cond").find(|x| x.attr("evt") == Some("onClick"))).and_then(|x| x.path(&["tgtEl", "spTgt"])).and_then(|x| x.num::<u32>("spid"));
                match (trig, c.child("childTnLst")) {
                    (Some(tr), Some(l)) => others.push((Some(tr), l)),
                    _ => lost = true,
                }
            }
            _ => lost = true,
        }
    });
    seqs.truncate(1);
    seqs.extend(others.into_iter().take(64));
    for (trigger, list) in seqs {
        for (k, click) in list.all_items("par").enumerate() {
            for (g, group) in click.path(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.all_items("par")).enumerate() {
                let group_ms = group.child("cTn").map_or(0, |c| pptx_clock(c).begin);
                for (j, ef) in group.path(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.all_items("par")).enumerate() {
                    let Some(c) = ef.child("cTn") else { continue };
                    let Some(class) = c.attr("presetClass").and_then(Class::of) else {
                        lost = true;
                        continue;
                    };
                    let start = match (k, g, j) {
                        (0, 0, 0) if trigger.is_none() => match c.attr("nodeType") {
                            Some("withEffect") => Start::With,
                            Some("afterEffect") => Start::After,
                            _ => Start::Click,
                        },
                        (_, 0, 0) => Start::Click,
                        (_, _, 0) => Start::After,
                        _ => Start::With,
                    };
                    let mut target = None;
                    ef.walk(&mut |e| {
                        if target.is_none() && e.is("spTgt") {
                            let para = e.path(&["txEl", "pRg"]).and_then(|r| r.num::<u32>("st")).map(|n| n.min(100_000));
                            target = e.num::<u32>("spid").map(|s| (s, para));
                        }
                    });
                    let Some((target, para)) = target else { continue };
                    let mut acts = vec![];
                    for e in c.child("childTnLst").into_iter().flat_map(|l| &l.children).take(MAX_ACTS) {
                        match pptx_act(e, src) {
                            Ok(a) => acts.push(a),
                            Err(l) => lost |= l,
                        }
                    }
                    let mut a = Anim { target, para, trigger, start, class, group_ms, acts, preset: c.num("presetID").unwrap_or(0), sub: c.num("presetSubtype").unwrap_or(0), clock: pptx_clock(c), ..Default::default() };
                    if a.acts.is_empty() {
                        continue;
                    }
                    if let Some((it, letters)) = c.child("iterate").and_then(|i| Some((i, match i.attr("type") {
                        Some("lt") => true,
                        Some("wd") => false,
                        _ => return None,
                    }))) {
                        let n = |k: &str| it.child(k).and_then(|e| e.num::<f64>("val"));
                        let gap = n("tmAbs").or_else(|| n("tmPct").map(|p| p / 100_000. * a.dur_ms() as f64)).unwrap_or(0.);
                        a.text = Some(ByText { letters, gap_ms: gap.clamp(0., MAX_MS as f64) });
                    }
                    for e in c.child("subTnLst").into_iter().flat_map(|l| &l.children).filter(|e| matches!(&*e.name, "set" | "animClr")).take(MAX_ACTS) {
                        a.after = a.after.or(pptx_after(e, src));
                        // ODF only dims with the next click.
                        lost |= a.after.is_some_and(|x| x.dim.is_some() && !x.next);
                        lost |= a.after.is_none();
                    }
                    if let Some(s) = c.child("subTnLst").and_then(|l| l.find("sndTgt")) {
                        a.sound = s.rel("embed").and_then(|r| src.sound(r, s.attr("name").unwrap_or_default())).map(|m| (m, s.attr("name").unwrap_or_default().chars().take(200).collect()));
                        lost |= a.sound.is_none();
                    }
                    if v.len() < MAX {
                        v.push(a);
                    }
                }
            }
        }
    }
    (v, lost)
}

/// Hands out `cTn` ids.
struct Ids(u32);
impl Ids {
    fn next(&mut self) -> u32 {
        self.0 += 1;
        self.0 - 1
    }
}
/// Attributes of a `cTn` that are its clock's.
fn pptx_timing(c: &Clock) -> String {
    let mut s = String::new();
    match c.repeat {
        Repeat::Once => {}
        Repeat::Times(n) => _ = write!(s, " repeatCount=\"{}\"", (n * 1000.).round()),
        Repeat::Forever => s += " repeatCount=\"indefinite\"",
    }
    for (k, v) in [("accel", c.accel), ("decel", c.decel)] {
        if v > 0. {
            let _ = write!(s, " {k}=\"{}\"", (v * 100_000.).round());
        }
    }
    if c.auto_rev {
        s += " autoRev=\"1\"";
    }
    s
}
fn pptx_color(c: u32) -> String {
    format!("<a:srgbClr val=\"{c:06X}\"/>")
}
fn pptx_written(attr: &str, v: &str) -> String {
    match hex(v).filter(|_| is_color(attr)) {
        Some(c) => format!("<p:clrVal>{}</p:clrVal>", pptx_color(c)),
        None => {
            let v = pptx_value(attr, v);
            let kind = if number(&v).is_some() { "fltVal" } else { "strVal" };
            format!("<p:{kind} val=\"{}\"/>", xml_escape(&v))
        }
    }
}
fn pptx_behaviour(a: &Act, tgt: &str, n: &mut Ids) -> String {
    let c = &a.clock;
    let dur = c.dur.map_or("indefinite".to_string(), |d| d.max(1).to_string());
    let fill = match c.hold {
        Some(true) => " fill=\"hold\"",
        Some(false) => " fill=\"remove\"",
        None => "",
    };
    let pace = if a.splines.is_empty() { String::new() } else { format!(" tmFilter=\"{}\"", splines_text(&a.splines)) };
    let wait = if c.begin > 0 || matches!(a.what, What::Set("visibility", _)) { format!("><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst></p:cTn>", c.begin) } else { "/>".into() };
    let tn = format!("<p:cTn id=\"{}\" dur=\"{dur}\"{}{fill}{pace}{wait}{tgt}", n.next(), pptx_timing(c));
    let over = if a.text { " override=\"childStyle\"" } else { "" };
    let bhvr = |more: &str, attrs: &[&str]| {
        let l: String = attrs.iter().map(|a| format!("<p:attrName>{a}</p:attrName>")).collect();
        let l = if l.is_empty() { l } else { format!("<p:attrNameLst>{l}</p:attrNameLst>") };
        format!("<p:cBhvr{over}{more}>{tn}{l}</p:cBhvr>")
    };
    let of = |a: &str| names::pptx_attr(a).map_or("style.visibility", |x| x.0);
    match &a.what {
        What::Set(attr, v) => format!("<p:set>{}<p:to>{}</p:to></p:set>", bhvr("", &[of(attr)]), match pptx_written(attr, v) {
            // These are names, even when they look like numbers.
            s if matches!(*attr, "opacity" | "visibility" | "font-family") => s.replace("fltVal", "strVal"),
            s => s,
        }),
        What::Change { attr, keys, formula, discrete, from, to, by, sum } => {
            let mut s = format!("<p:anim calcmode=\"{}\" valueType=\"{}\"", if *discrete { "discrete" } else { "lin" }, if is_color(attr) { "clr" } else if matches!(*attr, "visibility" | "font-weight" | "font-style" | "font-family" | "fill" | "stroke") { "str" } else { "num" });
            for (k, v) in [("from", from), ("to", to), ("by", by)] {
                if let Some(v) = v {
                    let _ = write!(s, " {k}=\"{}\"", xml_escape(&pptx_value(attr, v)));
                }
            }
            let _ = write!(s, ">{}", bhvr(if *sum { " additive=\"sum\"" } else { " additive=\"base\"" }, &[of(attr)]));
            if !keys.is_empty() {
                let f = formula.as_ref().map(|f| format!(" fmla=\"{}\"", xml_escape(&names::pptx_expression(f)))).unwrap_or_default();
                s += "<p:tavLst>";
                for (t, v) in keys {
                    let _ = write!(s, "<p:tav tm=\"{}\"{f}><p:val>{}</p:val></p:tav>", (t * 100_000.).round(), pptx_written(attr, v));
                }
                s += "</p:tavLst>";
            }
            s + "</p:anim>"
        }
        What::Color { attr, from, to, by, hsl, counter } => {
            let mut s = format!("<p:animClr clrSpc=\"{}\" dir=\"{}\">{}", if *hsl { "hsl" } else { "rgb" }, if *counter { "ccw" } else { "cw" }, bhvr("", &[of(attr)]));
            if let Some([h, sat, l]) = by {
                let _ = write!(s, "<p:by><p:hsl h=\"{}\" s=\"{}\" l=\"{}\"/></p:by>", (h * 60_000.).round(), (sat * 1000.).round(), (l * 1000.).round());
            }
            for (k, c) in [("from", from), ("to", to)] {
                if let Some(c) = c {
                    let _ = write!(s, "<p:{k}>{}</p:{k}>", pptx_color(*c));
                }
            }
            s + "</p:animClr>"
        }
        What::Turn { from, to, by } => {
            let mut s = "<p:animRot".to_string();
            for (k, v) in [("by", by), ("from", from), ("to", to)] {
                if let Some(v) = v {
                    let _ = write!(s, " {k}=\"{}\"", (v * 60_000.).round());
                }
            }
            format!("{s}>{}</p:animRot>", bhvr("", &["r"]))
        }
        What::Scale { from, to, by } => {
            let mut s = format!("<p:animScale>{}", bhvr("", &[]));
            for (k, v) in [("by", by), ("from", from), ("to", to)] {
                if let Some((x, y)) = v {
                    let _ = write!(s, "<p:{k} x=\"{}\" y=\"{}\"/>", (x * 100_000.).round(), (y * 100_000.).round());
                }
            }
            s + "</p:animScale>"
        }
        What::Motion(d) => format!("<p:animMotion origin=\"layout\" path=\"{} E\" pathEditMode=\"relative\" ptsTypes=\"\">{}</p:animMotion>", xml_escape(d), bhvr("", &["ppt_x", "ppt_y"])),
        What::Mask(k, sub, reverse, out) => format!("<p:animEffect transition=\"{}\" filter=\"{}\">{}</p:animEffect>", if *out { "out" } else { "in" }, names::filter(k, sub, *reverse).unwrap_or("fade"), bhvr("", &[])),
        What::Call(k) => format!("<p:cmd type=\"call\" cmd=\"{}\">{}</p:cmd>", names::pptx_call(k).map_or("stop", |c| c.2), bhvr("", &[])),
    }
}

/// One effect `para` of PowerPoint for shape `spid`. `media` gives the relationship of a sound.
fn pptx_effect(a: &Anim, spid: u32, kind: &str, n: &mut Ids, media: &mut dyn FnMut(usize) -> String) -> String {
    let own = n.next();
    let tgt = match a.para {
        Some(k) => format!("<p:tgtEl><p:spTgt spid=\"{spid}\"><p:txEl><p:pRg st=\"{k}\" end=\"{k}\"/></p:txEl></p:spTgt></p:tgtEl>"),
        None => format!("<p:tgtEl><p:spTgt spid=\"{spid}\"/></p:tgtEl>"),
    };
    let mut body: String = a.acts.iter().map(|x| pptx_behaviour(x, &tgt, n)).collect();
    // PowerPoint's transparency is said twice.
    if let Some(What::Set(_, v)) = a.acts.iter().map(|x| &x.what).find(|w| matches!(w, What::Set("opacity", _))) {
        let _ = write!(body, "<p:animEffect filter=\"image\" prLst=\"opacity: {}\"><p:cBhvr rctx=\"IE\"><p:cTn id=\"{}\" dur=\"indefinite\"/>{tgt}</p:cBhvr></p:animEffect>", xml_escape(v), n.next());
    }
    let end = if a.clock.until_click { "<p:endCondLst><p:cond evt=\"onNext\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:endCondLst>" } else { "" };
    let iterate = a.text.map(|t| {
        let kind = if t.letters { "lt" } else { "wd" };
        match a.dur_ms() {
            0 => format!("<p:iterate type=\"{kind}\"><p:tmAbs val=\"{}\"/></p:iterate>", t.gap_ms.round()),
            d => format!("<p:iterate type=\"{kind}\"><p:tmPct val=\"{}\"/></p:iterate>", (t.gap_ms / d as f64 * 100_000.).round()),
        }
    }).unwrap_or_default();
    let after = a.after.map(|x| {
        let (rel, wait) = match x.next {
            true => ("nextClick", "/>".to_string()),
            false => ("sameClick", format!("><p:stCondLst><p:cond evt=\"end\" delay=\"0\"><p:tn val=\"{own}\"/></p:cond></p:stCondLst></p:cTn>")),
        };
        let bhvr = |attr: &str| format!("<p:cBhvr override=\"childStyle\"><p:cTn dur=\"1\" fill=\"hold\" display=\"0\" masterRel=\"{rel}\" afterEffect=\"1\"{wait}{tgt}<p:attrNameLst><p:attrName>{attr}</p:attrName></p:attrNameLst></p:cBhvr>");
        match x.dim {
            Some(c) => format!("<p:animClr clrSpc=\"rgb\" dir=\"cw\">{}<p:to>{}</p:to></p:animClr>", bhvr("ppt_c"), pptx_color(c)),
            None => format!("<p:set>{}<p:to><p:strVal val=\"hidden\"/></p:to></p:set>", bhvr("style.visibility")),
        }
    }).unwrap_or_default();
    let sound = a.sound.as_ref().map(|(m, name)| {
        format!("<p:audio><p:cMediaNode><p:cTn id=\"{}\" display=\"0\" masterRel=\"sameClick\"><p:stCondLst><p:cond evt=\"begin\" delay=\"0\"><p:tn val=\"{own}\"/></p:cond></p:stCondLst><p:endCondLst><p:cond evt=\"onStopAudio\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:endCondLst></p:cTn><p:tgtEl><p:sndTgt r:embed=\"{}\" name=\"{}\"/></p:tgtEl></p:cMediaNode></p:audio>", n.next(), media(*m), xml_escape(name))
    }).unwrap_or_default();
    let sub_list = if a.after.is_some() || a.sound.is_some() { format!("<p:subTnLst>{after}{sound}</p:subTnLst>") } else { String::new() };
    let fill = if a.clock.hold == Some(false) { "remove" } else { "hold" };
    let (preset, class, sub, grp, timing) = (a.preset, a.class.pptx(), a.sub, a.class as u32, pptx_timing(&a.clock));
    format!("<p:par><p:cTn id=\"{own}\" presetID=\"{preset}\" presetClass=\"{class}\" presetSubtype=\"{sub}\"{timing} fill=\"{fill}\" grpId=\"{grp}\" nodeType=\"{kind}\"><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst>{end}{iterate}<p:childTnLst>{body}</p:childTnLst>{sub_list}</p:cTn></p:par>", a.clock.begin)
}

/// When each effect of a list starts within its click: (new click, new group).
fn grouping<'a>(v: impl Iterator<Item = &'a Anim>) -> Vec<(bool, bool)> {
    v.enumerate().map(|(k, a)| {
        let click = k == 0 || a.start == Start::Click;
        (click, click || a.start == Start::After)
    }).collect()
}

/// The clicks of one sequence; `interactive`: started by a click on a shape.
fn pptx_clicks(v: &[(&Anim, u32)], n: &mut Ids, interactive: bool, media: &mut dyn FnMut(usize) -> String) -> String {
    let mut clicks: Vec<Vec<(u32, String)>> = vec![];
    for ((a, spid), (click, group)) in v.iter().zip(grouping(v.iter().map(|x| x.0))) {
        let kind = match (a.start, click) {
            (Start::With, false) => "withEffect",
            (Start::After, false) => "afterEffect",
            (Start::With, true) if !interactive => "withEffect",
            (Start::After, true) if !interactive => "afterEffect",
            _ => "clickEffect",
        };
        if click {
            clicks.push(vec![]);
        }
        let c = clicks.last_mut().expect("click");
        if group {
            c.push((if click { 0 } else { a.group_ms }, String::new()));
        }
        let e = pptx_effect(a, *spid, kind, n, media);
        if let Some(g) = c.last_mut() {
            g.1 += &e;
        }
    }
    let mut s = String::new();
    for (k, c) in clicks.into_iter().enumerate() {
        let auto = if k == 0 && !interactive && v[0].0.start != Start::Click { "<p:cond evt=\"onBegin\" delay=\"0\"><p:tn val=\"2\"/></p:cond>" } else { "" };
        let wait = if interactive { "0" } else { "indefinite" };
        let _ = write!(s, "<p:par><p:cTn id=\"{}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{wait}\"/>{auto}</p:stCondLst><p:childTnLst>", n.next());
        for (begin, g) in c {
            let _ = write!(s, "<p:par><p:cTn id=\"{}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{begin}\"/></p:stCondLst><p:childTnLst>{g}</p:childTnLst></p:cTn></p:par>", n.next());
        }
        s += "</p:childTnLst></p:cTn></p:par>";
    }
    s
}

/// `p:timing` of a slide, with its shapes renamed by `ids` (model id to `cNvPr` id); empty if
/// there is nothing to animate. `texts` are the ones with text, by model id. `clips` are the videos and sounds with something to say of how
/// they play, by `cNvPr` id; `media` gives the relationship of a sound.
pub fn to_pptx(v: &[Anim], clips: &[(u32, super::media::Clip)], (ids, texts): (&HashMap<u32, u32>, &HashSet<u32>), media: &mut dyn FnMut(usize) -> String) -> String {
    let v: Vec<(&Anim, u32)> = v.iter().filter_map(|a| Some((a, *ids.get(&a.target)?))).filter(|(a, _)| a.trigger.is_none_or(|t| ids.contains_key(&t))).take(MAX).collect();
    if v.is_empty() && clips.is_empty() {
        return String::new();
    }
    // `cTn` 1 is the root, 2 the main sequence.
    let mut n = Ids(3);
    let main: Vec<(&Anim, u32)> = v.iter().filter(|x| x.0.trigger.is_none()).copied().collect();
    let mut s = String::from("<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><p:childTnLst>");
    if !main.is_empty() {
        let clicks = pptx_clicks(&main, &mut n, false, media);
        let _ = write!(s, "<p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>{clicks}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt=\"onPrev\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt=\"onNext\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq>");
    }
    for t in triggers(v.iter().map(|x| x.0)) {
        let mine: Vec<(&Anim, u32)> = v.iter().filter(|x| x.0.trigger == Some(t)).copied().collect();
        let id = n.next();
        let clicks = pptx_clicks(&mine, &mut n, true, media);
        let cond = format!("<p:cond evt=\"onClick\" delay=\"0\"><p:tgtEl><p:spTgt spid=\"{}\"/></p:tgtEl></p:cond>", ids[&t]);
        let _ = write!(s, "<p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"{id}\" restart=\"whenNotActive\" fill=\"hold\" evtFilter=\"cancelBubble\" nodeType=\"interactiveSeq\"><p:stCondLst>{cond}</p:stCondLst><p:endSync evt=\"end\" delay=\"0\"><p:rtn val=\"all\"/></p:endSync><p:childTnLst>{clicks}</p:childTnLst></p:cTn><p:nextCondLst>{cond}</p:nextCondLst></p:seq>");
    }
    for (spid, c) in clips.iter().take(MAX) {
        s += &super::media::pptx_node(c, *spid, n.next());
    }
    s += "</p:childTnLst></p:cTn></p:par></p:tnLst>";
    // The build list names the shapes with text: whether they come in whole or by paragraphs.
    let mut built: Vec<(u32, u32, bool)> = v.iter().filter(|x| texts.contains(&x.0.target)).map(|x| (x.1, x.0.class as u32, x.0.para.is_none())).collect();
    built.light_sort();
    built.dedup_by_key(|b| (b.0, b.1));
    if !built.is_empty() {
        s += "<p:bldLst>";
        for (spid, g, whole) in built {
            let _ = write!(s, "<p:bldP spid=\"{spid}\" grpId=\"{g}\" {}/>", if whole { "animBg=\"1\"" } else { "build=\"p\"" });
        }
        s += "</p:bldLst>";
    }
    s += "</p:timing>";
    s
}
/// Shapes whose clicks start effects, in the order they are named.
fn triggers<'a>(v: impl Iterator<Item = &'a Anim>) -> Vec<u32> {
    let mut order: Vec<u32> = vec![];
    for t in v.filter_map(|x| x.trigger) {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    order
}

// ---------- ODP ----------

fn odp_clock(e: &El) -> Clock {
    let time = |k: &str| e.attr(k).and_then(super::read_odp::duration_ms).unwrap_or(0).min(MAX_MS);
    let part = |k: &str| e.attr(k).and_then(number).unwrap_or(0.).clamp(0., 1.);
    Clock {
        begin: time("smil:begin"),
        dur: if e.attr("smil:dur") == Some("indefinite") { None } else { Some(time("smil:dur")) },
        accel: part("smil:accelerate"),
        decel: part("smil:decelerate"),
        auto_rev: e.attr("smil:autoReverse") == Some("true"),
        repeat: match e.attr("smil:repeatCount") {
            Some("indefinite") => Repeat::Forever,
            Some(n) => number(n).filter(|n| *n > 0. && *n != 1.).map_or(Repeat::Once, |n| Repeat::Times(n.min(10_000.))),
            None => Repeat::Once,
        },
        until_click: e.attr("smil:end") == Some("next"),
        hold: match e.attr("smil:fill") {
            Some("remove") => Some(false),
            Some("hold" | "freeze") => Some(true),
            _ => None,
        },
    }
}
fn pair(s: Option<&str>) -> Option<(f64, f64)> {
    let (a, b) = s?.split_once(',')?;
    Some((number(a)?, number(b)?))
}
/// `hsl(120,-12%,25%)` in degrees and per cent.
fn hsl(s: &str) -> Option<[f64; 3]> {
    let mut v = s.trim().strip_prefix("hsl(")?.strip_suffix(')')?.split(',').map(|x| number(x.trim().trim_end_matches('%')));
    Some([v.next()??, v.next()??, v.next()??])
}
/// The known attribute a behaviour changes.
fn odp_attr(e: &El) -> Option<&'static str> {
    names::pptx_attr(e.attr("smil:attributeName")?).map(|a| a.1)
}
fn odp_act(e: &El) -> Option<Act> {
    let a = |k: &str| e.attr(k);
    let own = |k: &str| a(k).map(String::from);
    let what = match &*e.n {
        "anim:set" => What::Set(odp_attr(e)?, own("smil:to")?),
        "anim:animate" => {
            let values: Vec<&str> = a("smil:values").map(|v| v.split(';').take(MAX_KEYS).collect()).unwrap_or_default();
            let times: Vec<f64> = a("smil:keyTimes").map(|v| v.split(';').take(MAX_KEYS).filter_map(number).collect()).unwrap_or_default();
            let last = values.len().saturating_sub(1).max(1) as f64;
            let keys = values.iter().enumerate().map(|(k, v)| (times.get(k).copied().unwrap_or(k as f64 / last).clamp(0., 1.), v.trim().to_string())).collect();
            What::Change { attr: odp_attr(e)?, keys, formula: own("anim:formula"), discrete: a("smil:calcMode") == Some("discrete"), from: own("smil:from"), to: own("smil:to"), by: own("smil:by"), sum: a("smil:additive") == Some("sum") }
        }
        "anim:animateColor" => {
            let (to, by) = (a("smil:to").and_then(hex), a("smil:by").and_then(hsl));
            if to.is_none() && by.is_none() {
                return None;
            }
            What::Color { attr: odp_attr(e)?, from: a("smil:from").and_then(hex), to, by, hsl: a("anim:color-interpolation") == Some("hsl"), counter: a("anim:color-interpolation-direction") == Some("counter-clockwise") }
        }
        "anim:animateTransform" => match a("svg:type") {
            Some("rotate") => {
                let d = |k: &str| a(k).and_then(number);
                What::Turn { from: d("smil:from"), to: d("smil:to"), by: d("smil:by") }
            }
            Some("scale") => What::Scale { from: pair(a("smil:from")), to: pair(a("smil:to")), by: pair(a("smil:by")) },
            _ => return None,
        },
        "anim:animateMotion" => What::Motion(a("svg:path")?.chars().take(100_000).collect()),
        "anim:transitionFilter" => {
            let (kind, sub, reverse) = (a("smil:type")?, a("smil:subtype").unwrap_or(""), a("smil:direction") == Some("reverse"));
            let (kind, sub, reverse) = match names::nearest(kind, sub, reverse) {
                Some((w, ..)) => w,
                None => (kind, sub, reverse),
            };
            names::filter(kind, sub, reverse)?;
            What::Mask(kind.into(), sub.into(), reverse, a("smil:mode") == Some("out"))
        }
        "anim:command" => What::Call(names::pptx_call(a("anim:command")?)?.0),
        _ => return None,
    };
    Some(Act { clock: odp_clock(e), what, splines: a("smil:keySplines").map(splines).unwrap_or_default(), text: a("anim:sub-item") == Some("text") })
}
/// What an effect that does not say it is for: it shows, it hides or it draws attention.
fn class_of(acts: &[Act]) -> Class {
    let sets = |v: &str| acts.iter().any(|a| matches!(&a.what, What::Set("visibility", x) if x == v));
    if sets("hidden") {
        Class::Exit
    } else if sets("visible") {
        Class::Entrance
    } else if acts.iter().any(|a| matches!(a.what, What::Motion(_))) {
        Class::Path
    } else if acts.iter().any(|a| matches!(a.what, What::Call(_))) {
        Class::Media
    } else {
        Class::Emphasis
    }
}

/// What becomes of a shape after its effect, as LibreOffice says it: a behaviour next to the effects
/// that names its own (`presentation:master-element`), or inside it in what it converts.
/// `same`: in the group of its effect.
fn odp_after(e: &El, same: bool) -> Option<After> {
    match (&*e.n, e.attr("smil:attributeName")?) {
        ("anim:animateColor", "dim") => Some(After { dim: Some(hex(e.attr("smil:to")?)?), next: true }),
        ("anim:set", "visibility") if e.attr("smil:to") == Some("hidden") => Some(After { dim: None, next: !same }),
        _ => None,
    }
}

/// Shape id of a trigger: `id4.click` or `id4.click+0s`.
fn odp_trigger(begin: Option<&str>) -> Option<&str> {
    let b = begin?.trim();
    let (id, rest) = b.split_once('.')?;
    (rest.starts_with("click") && !id.is_empty()).then_some(id)
}

/// How an ODP page names things: shapes, paragraphs (to the shape and the paragraph's position)
/// and the sounds inside the file.
pub struct OdpNames<'a> {
    pub shape: &'a dyn Fn(&str) -> u32,
    pub para: &'a dyn Fn(&str) -> Option<(u32, u32)>,
    pub sound: &'a mut dyn FnMut(&str) -> Option<usize>,
    /// The file is one of ours.
    pub ours: bool,
}

fn is_par(e: &&El) -> bool {
    matches!(&*e.n, "anim:par" | "anim:iterate")
}

/// The effects of an ODP page (main sequence, then triggers); the flag says something was left
/// out.
pub fn from_odp(page: &El, names: &mut OdpNames) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut lost = false;
    let Some(root) = page.all_items("anim:par").find(|a| a.attr("presentation:node-type") == Some("timing-root")) else { return (v, lost) };
    let seqs: Vec<&El> = root.elems().filter(|e| e.is("anim:seq")).collect();
    let main = seqs.iter().filter(|s| s.attr("presentation:node-type") == Some("main-sequence"));
    let interactive = seqs.iter().filter(|s| s.attr("presentation:node-type") == Some("interactive-sequence"));
    // The effects by their name in the file, with the group they are in, and what comes after them.
    let mut made: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut afters: Vec<(&str, usize, &El)> = vec![];
    let mut groups = 0;
    lost |= seqs.iter().any(|s| !matches!(s.attr("presentation:node-type"), Some("main-sequence" | "interactive-sequence")));
    for (s, is_main) in main.map(|s| (s, true)).chain(interactive.map(|s| (s, false))) {
        // A trigger names its shape on the sequence or on its clicks.
        let seq_trigger = odp_trigger(s.attr("smil:begin"));
        for click in s.all_items("anim:par") {
            let trigger = if is_main {
                None
            } else {
                match odp_trigger(click.attr("smil:begin")).or(seq_trigger) {
                    Some(t) => Some((names.shape)(t)),
                    None => {
                        lost = true;
                        continue;
                    }
                }
            };
            for (g, group) in click.all_items("anim:par").enumerate() {
                let group_ms = odp_clock(group).begin;
                groups += 1;
                afters.extend(group.elems().filter_map(|e| Some((e.attr("presentation:master-element")?, groups, e))).take(MAX - afters.len().min(MAX)));
                for (j, ef) in group.elems().filter(is_par).enumerate() {
                    let start = match ef.attr("presentation:node-type") {
                        Some("with-previous") => Start::With,
                        Some("after-previous") => Start::After,
                        Some("on-click") => Start::Click,
                        // By where it is, when it does not say.
                        _ if g == 0 && j == 0 => Start::Click,
                        _ if j == 0 => Start::After,
                        _ => Start::With,
                    };
                    let mut target = ef.attr("smil:targetElement");
                    let mut acts = vec![];
                    let mut sound = None;
                    let mut after: Option<(After, &El)> = None;
                    let mut sure = true;
                    let mut near = None;
                    let class_said = ef.attr("presentation:preset-class");
                    for b in ef.elems().take(MAX_ACTS) {
                        if b.is("anim:audio") {
                            sound = b.attr("xlink:href").and_then(|h| Some(((names.sound)(h)?, super::media::file_name(h))));
                            lost |= sound.is_none();
                            continue;
                        }
                        target = target.or(b.attr("smil:targetElement"));
                        // An exit hides by itself, at its own time.
                        let begin = b.attr("smil:begin");
                        if begin.is_none_or(|b| b.contains(".end")) && (b.attr("smil:attributeName") == Some("dim") || class_said != Some("exit") || begin.is_some()) {
                            if let Some(x) = odp_after(b, begin.is_some()) {
                                after = Some((x, b));
                                // One that does not say what it is may be an exit.
                                sure = x.dim.is_some() || class_said.is_some() || begin.is_some();
                                continue;
                            }
                        }
                        let wipe = b.attr("smil:type").map(|k| (k, b.attr("smil:subtype").unwrap_or(""), b.attr("smil:direction") == Some("reverse")));
                        if let Some((w, (_, preset, sub))) = wipe.and_then(|w| Some((w, names::nearest(w.0, w.1, w.2)?))) {
                            lost |= w.0 != "clockWipe" || w.2;
                            near = Some((preset, sub));
                        }
                        match odp_act(b) {
                            Some(mut a) => {
                                // How much bigger, and PowerPoint how big. Ours said it as PowerPoint for a
                                // while, but for the flash bulb of the first ones.
                                if let What::Scale { by: Some((x, y)), .. } = &mut a.what {
                                    let bulb = ef.attr("presentation:preset-id") == Some("ooo-emphasis-flash-bulb") && *x < 0.5 && *y < 0.5;
                                    if !names.ours || b.attr("ro:by") == Some("more") || bulb {
                                        (*x, *y) = (*x + 1., *y + 1.);
                                    }
                                }
                                a.text |= ef.attr("anim:sub-item") == Some("text");
                                acts.push(a);
                            }
                            None => lost = true,
                        }
                    }
                    // After an effect that does nothing else, it is what the effect does.
                    sure |= acts.iter().any(|a| matches!(&a.what, What::Set("visibility", v) if v == "visible"));
                    if let (true, Some((_, b))) = (acts.is_empty() || !sure, after) {
                        after = None;
                        acts.extend(odp_act(b));
                        lost |= acts.is_empty();
                    }
                    let after = after.map(|a| a.0);
                    let Some(t) = target.filter(|_| !acts.is_empty()) else { continue };
                    let (target, para) = match (names.para)(t) {
                        Some((shape, k)) => (shape, Some(k)),
                        None => ((names.shape)(t), None),
                    };
                    let class = match class_said {
                        Some(c) => match Class::of(c) {
                            Some(c) => c,
                            None => {
                                lost = true;
                                continue;
                            }
                        },
                        None => class_of(&acts),
                    };
                    let mut preset = names::preset_id(class, ef.attr("presentation:preset-id").unwrap_or(""));
                    // LibreOffice leaves the preset of the ones it converts empty.
                    if let Some(What::Call(k)) = acts.first().map(|a| &a.what).filter(|_| class == Class::Media) {
                        preset = names::pptx_call(k).map_or(preset, |c| c.1);
                    }
                    let sub = ef.attr("presentation:preset-sub-type").map_or(0, |s| names::option_id(class, preset, s));
                    let (preset, sub) = near.filter(|_| preset == 0).unwrap_or((preset, sub));
                    let text = ef.is("anim:iterate").then(|| ef.attr("anim:iterate-type")).flatten().and_then(|t| {
                        let letters = match t {
                            "by-letter" => true,
                            "by-word" => false,
                            _ => return None,
                        };
                        let gap = ef.attr("anim:iterate-interval").and_then(super::read_odp::duration).unwrap_or(0.).min(MAX_MS as f64);
                        Some(ByText { letters, gap_ms: gap })
                    });
                    if v.len() < MAX {
                        if let Some(id) = ef.attr("xml:id").or(ef.attr("anim:id")) {
                            made.insert(id, (v.len(), groups));
                        }
                        v.push(Anim { target, class, preset, sub, start, clock: odp_clock(ef), group_ms, text, acts, sound, para, trigger, after });
                    }
                }
            }
        }
    }
    for (master, group, e) in afters {
        match made.get(master).and_then(|(k, g)| Some((*k, odp_after(e, group == *g)?))) {
            Some((k, a)) => v[k].after = Some(a),
            None => lost = true,
        }
    }
    (v, lost)
}

fn secs(ms: f64) -> String {
    let s = format!("{:.3}", ms / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}s")
}
/// The wait between letters is a part of how long the effect lasts, and just appearing lasts a millisecond.
fn brief(ms: f64) -> String {
    let s = format!("{:.7}", ms / 1000.);
    format!("{}s", s.trim_end_matches('0').trim_end_matches('.'))
}
fn odp_timing(c: &Clock) -> String {
    let mut s = String::new();
    match c.hold {
        Some(true) => s += " smil:fill=\"hold\"",
        Some(false) => s += " smil:fill=\"remove\"",
        None => {}
    }
    for (k, v) in [("accelerate", c.accel), ("decelerate", c.decel)] {
        if v > 0. {
            let _ = write!(s, " smil:{k}=\"{}\"", short(v));
        }
    }
    if c.auto_rev {
        s += " smil:autoReverse=\"true\"";
    }
    match c.repeat {
        Repeat::Once => {}
        Repeat::Times(n) => _ = write!(s, " smil:repeatCount=\"{}\"", short(n)),
        Repeat::Forever => s += " smil:repeatCount=\"indefinite\"",
    }
    if c.until_click {
        s += " smil:end=\"next\"";
    }
    s
}
fn odp_behaviour(a: &Act, t: &str) -> String {
    let c = &a.clock;
    let begin = if c.begin > 0 || matches!(a.what, What::Set("visibility", _)) { format!(" smil:begin=\"{}\"", secs(c.begin as f64)) } else { String::new() };
    let mut s = format!("{begin} smil:dur=\"{}\"{} smil:targetElement=\"{t}\"", c.dur.map_or("indefinite".into(), |d| secs(d.max(1) as f64)), odp_timing(c));
    if a.text {
        s += " anim:sub-item=\"text\"";
    }
    if !a.splines.is_empty() {
        let _ = write!(s, " smil:keySplines=\"{}\"", splines_text(&a.splines));
    }
    let mut put = |k: &str, v: Option<String>| {
        if let Some(v) = v {
            let _ = write!(s, " {k}=\"{}\"", xml_escape(&v));
        }
    };
    let hex = |c: u32| format!("#{c:06x}");
    let two = |p: (f64, f64)| format!("{},{}", short(p.0), short(p.1));
    let name = match &a.what {
        What::Set(attr, v) => {
            put("smil:attributeName", Some(attr.to_string()));
            put("smil:to", Some(v.clone()));
            "set"
        }
        What::Change { attr, keys, formula, discrete, from, to, by, sum } => {
            put("smil:attributeName", Some(attr.to_string()));
            if !keys.is_empty() {
                put("smil:values", Some(keys.iter().map(|k| k.1.as_str()).collect::<Vec<_>>().join(";")));
                put("smil:keyTimes", Some(keys.iter().map(|k| short(k.0)).collect::<Vec<_>>().join(";")));
            }
            put("anim:formula", formula.clone());
            put("smil:calcMode", discrete.then(|| "discrete".into()));
            put("smil:from", from.clone());
            put("smil:to", to.clone());
            put("smil:by", by.clone());
            put("smil:additive", sum.then(|| "sum".into()));
            "animate"
        }
        What::Color { attr, from, to, by, hsl, counter } => {
            put("smil:attributeName", Some(attr.to_string()));
            put("smil:from", from.map(hex));
            put("smil:to", to.map(hex));
            // Whole percentages: LibreOffice reads no others.
            put("smil:by", by.map(|b| format!("hsl({},{}%,{}%)", b[0].round(), b[1].round(), b[2].round())));
            put("anim:color-interpolation", Some(if *hsl { "hsl" } else { "rgb" }.into()));
            put("anim:color-interpolation-direction", Some(if *counter { "counter-clockwise" } else { "clockwise" }.into()));
            "animateColor"
        }
        What::Turn { from, to, by } => {
            put("smil:from", from.map(short));
            put("smil:to", to.map(short));
            put("smil:by", by.map(short));
            put("svg:type", Some("rotate".into()));
            "animateTransform"
        }
        What::Scale { from, to, by } => {
            put("smil:from", from.map(two));
            put("smil:to", to.map(two));
            put("smil:by", by.map(|(x, y)| two((x - 1., y - 1.))));
            put("ro:by", by.map(|_| "more".into()));
            put("svg:type", Some("scale".into()));
            "animateTransform"
        }
        What::Motion(d) => {
            put("svg:path", Some(d.clone()));
            "animateMotion"
        }
        What::Mask(k, sub, reverse, out) => {
            put("smil:type", Some(k.clone()));
            put("smil:subtype", (!sub.is_empty()).then(|| sub.clone()));
            put("smil:mode", out.then(|| "out".into()));
            put("smil:direction", reverse.then(|| "reverse".into()));
            "transitionFilter"
        }
        What::Call(k) => {
            put("anim:command", Some(k.to_string()));
            "command"
        }
    };
    format!("<anim:{name}{s}/>")
}

/// One effect of LibreOffice, as it writes its presets. `media` gives where a sound is.
fn odp_effect(a: &Anim, t: &str, own: Option<&str>, start: &str, media: &dyn Fn(usize) -> String) -> String {
    let mut body: String = a.acts.iter().map(|x| odp_behaviour(x, t)).collect();
    if let Some((m, _)) = &a.sound {
        let _ = write!(body, "<anim:audio xlink:href=\"{}\"/>", xml_escape(&media(*m)));
    }
    let clock = Clock { hold: a.clock.hold.or(Some(true)), ..a.clock };
    let own = own.map(|o| format!(" xml:id=\"{o}\" anim:id=\"{o}\"")).unwrap_or_default();
    let mut s = format!("{own} smil:begin=\"{}\"{} presentation:node-type=\"{start}\" presentation:preset-class=\"{}\"", secs(clock.begin as f64), odp_timing(&clock), a.class.odp());
    let name = names::preset(a.class, a.preset);
    if !name.is_empty() {
        let _ = write!(s, " presentation:preset-id=\"{name}\"");
    }
    if let Some(o) = names::option(a.class, a.preset, a.sub) {
        let _ = write!(s, " presentation:preset-sub-type=\"{o}\"");
    }
    match a.text {
        Some(x) => format!("<anim:iterate{s} smil:targetElement=\"{t}\" anim:iterate-type=\"{}\" anim:iterate-interval=\"{}\">{body}</anim:iterate>", if x.letters { "by-letter" } else { "by-word" }, brief(x.gap_ms)),
        None => format!("<anim:par{s}>{body}</anim:par>"),
    }
}

/// Name of a paragraph of a shape named `shape` (its `xml:id`).
pub fn para_id(shape: &str, k: u32) -> String {
    format!("{shape}p{k}")
}

/// What becomes of `t` after the effect named `own`, from `begin` on.
fn odp_after_node(a: After, t: &str, own: &str, begin: &str) -> String {
    let (name, what) = match a.dim {
        Some(c) => ("animateColor", format!("smil:attributeName=\"dim\" smil:to=\"#{c:06x}\" anim:color-interpolation=\"rgb\" anim:color-interpolation-direction=\"clockwise\"")),
        None => ("set", "smil:attributeName=\"visibility\" smil:to=\"hidden\"".to_string()),
    };
    format!("<anim:{name} smil:begin=\"{begin}\" smil:dur=\"0.001s\" smil:fill=\"hold\" presentation:master-element=\"{own}\" smil:targetElement=\"{t}\" {what}/>")
}

/// The clicks of one sequence; `trigger`: the shape whose click plays them. `n` counts the effects
/// that need a name.
fn odp_clicks(v: &[(&Anim, String)], trigger: Option<&str>, n: &mut u32, media: &dyn Fn(usize) -> String) -> String {
    // What waits for the next click: its first group begins with it.
    let mut waiting = String::new();
    let mut s = String::new();
    let mut opened = false;
    for ((a, t), (click, group)) in v.iter().zip(grouping(v.iter().map(|x| x.0))) {
        if group && opened {
            s += "</anim:par>";
        }
        if click && opened {
            s += "</anim:par>";
        }
        if click {
            // The first effects start with the slide when they do not wait for a click.
            let when = match trigger {
                Some(tr) => format!("{tr}.click"),
                None if a.start == Start::Click => "next".into(),
                None => "0s".into(),
            };
            let _ = write!(s, "<anim:par smil:begin=\"{when}\" smil:fill=\"hold\">");
        }
        if group {
            let _ = write!(s, "<anim:par smil:begin=\"{}\" smil:fill=\"hold\">", secs(if click { 0. } else { a.group_ms as f64 }));
            if click {
                s += &std::mem::take(&mut waiting);
            }
        }
        opened = true;
        let start = match a.start {
            Start::With if !click => "with-previous",
            Start::After if !click => "after-previous",
            Start::With if trigger.is_none() => "with-previous",
            Start::After if trigger.is_none() => "after-previous",
            _ => "on-click",
        };
        // LibreOffice always dims with the next click.
        let next = a.after.is_some_and(|x| x.next || x.dim.is_some());
        let own = a.after.map(|_| {
            *n += 1;
            format!("{t}fx{n}")
        });
        s += &odp_effect(a, t, own.as_deref(), start, media);
        if let (Some(x), Some(own)) = (a.after, own) {
            match next {
                true => waiting += &odp_after_node(x, t, &own, "0s"),
                false => s += &odp_after_node(x, t, &own, &format!("{own}.end+0s")),
            }
        }
    }
    s += "</anim:par></anim:par>";
    if !waiting.is_empty() {
        // LibreOffice adds a click for it.
        let when = trigger.map_or("next".into(), |t| format!("{t}.click"));
        let _ = write!(s, "<anim:par smil:begin=\"{when}\" smil:fill=\"hold\"><anim:par smil:begin=\"0s\" smil:fill=\"hold\">{waiting}</anim:par></anim:par>");
    }
    s
}

/// The sequences of an ODP page, with each shape named by `id` and each sound by `media`; empty
/// if there is nothing.
pub fn to_odp(v: &[Anim], id: &dyn Fn(u32) -> Option<String>, media: &dyn Fn(usize) -> String) -> String {
    let v: Vec<(&Anim, String)> = v
        .iter()
        .filter(|a| a.trigger.is_none_or(|t| id(t).is_some()))
        .filter_map(|a| {
            let s = id(a.target)?;
            Some((a, a.para.map_or(s.clone(), |k| para_id(&s, k))))
        })
        .take(MAX)
        .collect();
    let of = |t: Option<u32>| -> Vec<(&Anim, String)> { v.iter().filter(|x| x.0.trigger == t).cloned().collect() };
    let mut s = String::new();
    let mut n = 0;
    let main = of(None);
    if !main.is_empty() {
        let _ = write!(s, "<anim:seq smil:dur=\"indefinite\" presentation:node-type=\"main-sequence\">{}</anim:seq>", odp_clicks(&main, None, &mut n, media));
    }
    for t in triggers(v.iter().map(|x| x.0)) {
        let Some(tr) = id(t) else { continue };
        let _ = write!(s, "<anim:seq smil:fill=\"hold\" smil:restart=\"whenNotActive\" smil:endsync=\"all\" presentation:node-type=\"interactive-sequence\">{}</anim:seq>", odp_clicks(&of(Some(t)), Some(&tr), &mut n, media));
    }
    s
}

#[cfg(test)]
#[path = "animations_tests.rs"]
mod tests;

/// Shapes (model ids) that some effect animates and that are on the slide.
pub fn targets(v: &[Anim], shapes: &[super::model::Shape]) -> Vec<u32> {
    fn collect(v: &[super::model::Shape], s: &mut std::collections::HashSet<u32>) {
        for f in v {
            s.extend(f.id);
            if let super::model::Kind::Group(h) = &f.kind {
                collect(h, s);
            }
        }
    }
    if v.is_empty() {
        return vec![];
    }
    let mut any = std::collections::HashSet::new();
    collect(shapes, &mut any);
    v.iter().flat_map(|a| [Some(a.target), a.trigger]).flatten().filter(|t| any.contains(t)).collect()
}

/// (shape, paragraph) pairs some effect builds by themselves.
pub fn paragraph_targets(v: &[Anim]) -> std::collections::HashSet<(u32, u32)> {
    v.iter().filter_map(|a| Some((a.target, a.para?))).collect()
}
