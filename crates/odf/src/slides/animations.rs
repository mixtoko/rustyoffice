//! Object animations of a slide, between PPTX (`p:timing`) and ODP (SMIL `anim:` nodes): the
//! main sequence and the sequences started by a click on a shape (triggers), with the common
//! entrance and exit effects, pulse and spin, straight motion paths, each with its start (on
//! click, with or after the previous one), delay and duration, on a whole shape or on one
//! paragraph of its text. Effects that are not one of these become the closest one, with a
//! warning.
use super::dom::El;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

/// At most this many effects per slide.
const MAX: usize = 2000;
/// Longest delay or duration kept, in milliseconds.
const MAX_MS: u32 = 600_000;

/// Side an effect comes from (or goes to).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Appear,
    Fade,
    Fly(Side),
    Wipe(Side),
    Zoom,
    Pulse,
    Spin,
    /// Straight motion path to this point, in thousandths of the slide's width and height.
    Path(i32, i32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Click,
    With,
    After,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anim {
    /// Model id of the shape (`Shape::id`).
    pub target: u32,
    pub kind: Kind,
    pub exit: bool,
    pub start: Start,
    pub delay_ms: u32,
    pub dur_ms: u32,
    /// Only this paragraph of the shape's text.
    pub para: Option<u32>,
    /// Model id of the shape whose click starts it, if it is not in the main sequence.
    pub trigger: Option<u32>,
}
impl Kind {
    fn emphasis(self) -> bool {
        matches!(self, Kind::Pulse | Kind::Spin | Kind::Path(..))
    }
}

/// End point of a path (`M 0 0 L 0.25 0 E`), in thousandths.
fn path_end(d: &str) -> Option<(i32, i32)> {
    let n: Vec<f64> = d.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
    let (x, y) = (n.get(n.len().checked_sub(2)?)?, n.last()?);
    let c = |v: f64| (v * 1000.).round().clamp(-30000., 30000.) as i32;
    Some((c(*x), c(*y)))
}
fn ms(v: f64) -> u32 {
    v.clamp(0., MAX_MS as f64) as u32
}

// ---------- PPTX ----------

fn ctn_delay(para: &Node) -> u32 {
    para.child("cTn").and_then(|c| c.path(&["stCondLst", "cond"])).and_then(|c| c.num::<f64>("delay")).map_or(0, ms)
}
/// Longest behaviour of an effect, twice if it goes back.
fn pptx_duration(ef: &Node) -> u32 {
    let mut end = 0u32;
    if let Some(l) = ef.path(&["cTn", "childTnLst"]) {
        l.walk(&mut |e| {
            if e.is("cTn") {
                let d = e.num::<f64>("dur").map_or(0, ms) * if e.attr("autoRev") == Some("1") { 2 } else { 1 };
                let r = e.path(&["stCondLst", "cond"]).and_then(|c| c.num::<f64>("delay")).map_or(0, ms);
                end = end.max(d.saturating_add(r));
            }
        });
    }
    end.min(MAX_MS)
}
fn pptx_side(sub: Option<u32>, default: Side) -> Side {
    match sub {
        Some(1) => Side::Top,
        Some(2) => Side::Right,
        Some(4) => Side::Bottom,
        Some(8) => Side::Left,
        _ => default,
    }
}
/// The kind of a PowerPoint effect (its `cTn`), whether it is an exit and whether it is exact.
fn pptx_kind(c: &Node) -> Option<(Kind, bool, bool)> {
    let exit = match c.attr("presetClass") {
        Some("entr") => false,
        Some("exit") => true,
        Some("emph") => {
            let mut rotates = false;
            c.walk(&mut |e| rotates |= e.is("animRot"));
            let exact = matches!(c.num::<u32>("presetID"), Some(8 | 26));
            return Some((if rotates { Kind::Spin } else { Kind::Pulse }, false, exact));
        }
        Some("path") => {
            let mut end = None;
            c.walk(&mut |e| {
                if end.is_none() && e.is("animMotion") {
                    end = e.attr("path").and_then(path_end);
                }
            });
            return end.map(|(x, y)| (Kind::Path(x, y), false, true));
        }
        _ => return None,
    };
    let sub = c.num::<u32>("presetSubtype");
    Some(match c.num::<u32>("presetID") {
        Some(1) => (Kind::Appear, exit, true),
        Some(10) => (Kind::Fade, exit, true),
        Some(2) => (Kind::Fly(pptx_side(sub, Side::Bottom)), exit, true),
        Some(7 | 12) => (Kind::Fly(pptx_side(sub, Side::Bottom)), exit, false),
        Some(22) => (Kind::Wipe(pptx_side(sub, Side::Bottom)), exit, true),
        Some(23 | 53) => (Kind::Zoom, exit, true),
        Some(31) => (Kind::Zoom, exit, false),
        Some(9 | 16 | 17 | 18 | 3 | 4 | 5 | 6 | 8 | 13 | 14 | 21 | 26) => (Kind::Fade, exit, false),
        _ => (Kind::Appear, exit, false),
    })
}

/// The effects of a PowerPoint slide (main sequence, then triggers); the flag says some effect
/// was approximated or left out.
pub fn from_pptx(sld: &Node) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut approx = false;
    let Some(t) = sld.child("timing") else { return (v, approx) };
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
                    _ => approx = true,
                }
            }
            _ => approx = true,
        }
    });
    seqs.truncate(1);
    seqs.extend(others.into_iter().take(64));
    for (trigger, list) in seqs {
        for (k, click) in list.all_items("par").enumerate() {
            for (g, group) in click.path(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.all_items("par")).enumerate() {
                for (j, ef) in group.path(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.all_items("par")).enumerate() {
                    let Some(c) = ef.child("cTn") else { continue };
                    let Some((kind, exit, exact)) = pptx_kind(c) else {
                        approx = true;
                        continue;
                    };
                    approx |= !exact;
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
                    if v.len() < MAX {
                        v.push(Anim { target, kind, exit, start, delay_ms: ctn_delay(ef), dur_ms: pptx_duration(ef), para, trigger });
                    }
                }
            }
        }
    }
    (v, approx)
}

fn pptx_sub(s: Side) -> u32 {
    match s {
        Side::Top => 1,
        Side::Right => 2,
        Side::Bottom => 4,
        Side::Left => 8,
    }
}

/// One effect `para` of PowerPoint for shape `spid`.
fn pptx_effect(a: &Anim, spid: u32, kind: &str, n: &mut u32) -> String {
    let mut next = || {
        *n += 1;
        *n - 1
    };
    let dur = a.dur_ms.max(1);
    let tgt = match a.para {
        Some(k) => format!("<p:tgtEl><p:spTgt spid=\"{spid}\"><p:txEl><p:pRg st=\"{k}\" end=\"{k}\"/></p:txEl></p:spTgt></p:tgtEl>"),
        None => format!("<p:tgtEl><p:spTgt spid=\"{spid}\"/></p:tgtEl>"),
    };
    let exit = a.exit && !a.kind.emphasis();
    let vis = if exit { "hidden" } else { "visible" };
    let set = |id: u32, delay: u32| format!("<p:set><p:cBhvr><p:cTn id=\"{id}\" dur=\"1\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{delay}\"/></p:stCondLst></p:cTn>{tgt}<p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val=\"{vis}\"/></p:to></p:set>");
    let anim = |attr: &str, de: &str, al: &str, id: u32| format!("<p:anim calcmode=\"lin\" valueType=\"num\"><p:cBhvr additive=\"base\"><p:cTn id=\"{id}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>{attr}</p:attrName></p:attrNameLst></p:cBhvr><p:tavLst><p:tav tm=\"0\"><p:val><p:strVal val=\"{de}\"/></p:val></p:tav><p:tav tm=\"100000\"><p:val><p:strVal val=\"{al}\"/></p:val></p:tav></p:tavLst></p:anim>");
    let filter = |f: &str, id: u32| format!("<p:animEffect transition=\"{}\" filter=\"{f}\"><p:cBhvr><p:cTn id=\"{id}\" dur=\"{dur}\"/>{tgt}</p:cBhvr></p:animEffect>", if exit { "out" } else { "in" });
    // Exits hide the shape at the end, entrances show it at the start.
    let end = if exit { dur.saturating_sub(1) } else { 0 };
    let wrap = |body: String, set: String| if exit { format!("{body}{set}") } else { format!("{set}{body}") };
    let (preset, sub, body) = match a.kind {
        Kind::Appear => (1, 0, set(next(), 0)),
        Kind::Fade => {
            let f = filter("fade", next());
            (10, 0, wrap(f, set(next(), end)))
        }
        Kind::Fly(s) => {
            let outside = match s {
                Side::Left => ("ppt_x", "0-#ppt_w/2"),
                Side::Right => ("ppt_x", "1+#ppt_w/2"),
                Side::Top => ("ppt_y", "0-#ppt_h/2"),
                Side::Bottom => ("ppt_y", "1+#ppt_h/2"),
            };
            let (other, still) = if outside.0 == "ppt_x" { ("ppt_y", "#ppt_y") } else { ("ppt_x", "#ppt_x") };
            let is_own = format!("#{}", outside.0);
            let (de, al) = if exit { (is_own.as_str(), outside.1) } else { (outside.1, is_own.as_str()) };
            let m = format!("{}{}", anim(outside.0, de, al, next()), anim(other, still, still, next()));
            (2, pptx_sub(s), wrap(m, set(next(), end)))
        }
        Kind::Wipe(s) => {
            let f = match s {
                Side::Left => "wipe(left)",
                Side::Right => "wipe(right)",
                Side::Top => "wipe(up)",
                Side::Bottom => "wipe(down)",
            };
            let f = filter(f, next());
            (22, pptx_sub(s), wrap(f, set(next(), end)))
        }
        Kind::Zoom => {
            let (w, h) = if exit { (("#ppt_w", "0"), ("#ppt_h", "0")) } else { (("0", "#ppt_w"), ("0", "#ppt_h")) };
            let m = format!("{}{}{}", anim("ppt_w", w.0, w.1, next()), anim("ppt_h", h.0, h.1, next()), filter("fade", next()));
            (53, 16, wrap(m, set(next(), end)))
        }
        Kind::Pulse => (26, 0, format!("<p:animScale><p:cBhvr><p:cTn id=\"{}\" dur=\"{}\" autoRev=\"1\" fill=\"hold\"/>{tgt}</p:cBhvr><p:by x=\"105000\" y=\"105000\"/></p:animScale>", next(), (dur / 2).max(1))),
        Kind::Spin => (8, 0, format!("<p:animRot by=\"21600000\"><p:cBhvr><p:cTn id=\"{}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>r</p:attrName></p:attrNameLst></p:cBhvr></p:animRot>", next())),
        Kind::Path(x, y) => (
            42,
            0,
            format!(
                "<p:animMotion origin=\"layout\" path=\"M 0 0 L {} {} E\" pathEditMode=\"relative\" ptsTypes=\"\"><p:cBhvr><p:cTn id=\"{}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>ppt_x</p:attrName><p:attrName>ppt_y</p:attrName></p:attrNameLst></p:cBhvr><p:rCtr x=\"{}\" y=\"{}\"/></p:animMotion>",
                x as f32 / 1000.,
                y as f32 / 1000.,
                next(),
                x * 50,
                y * 50
            ),
        ),
    };
    let (class, grp) = match a.kind {
        Kind::Pulse | Kind::Spin => ("emph", 2),
        Kind::Path(..) => ("path", 3),
        _ if exit => ("exit", 1),
        _ => ("entr", 0),
    };
    format!("<p:par><p:cTn id=\"{}\" presetID=\"{preset}\" presetClass=\"{class}\" presetSubtype=\"{sub}\" fill=\"hold\" grpId=\"{grp}\" nodeType=\"{kind}\"><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst><p:childTnLst>{body}</p:childTnLst></p:cTn></p:par>", next(), a.delay_ms.min(MAX_MS))
}

/// When each effect of a list starts within its click: (new click, new group).
fn grouping(v: &[Anim]) -> Vec<(bool, bool)> {
    v.iter().enumerate().map(|(k, a)| {
        let click = k == 0 || a.start == Start::Click;
        (click, click || a.start == Start::After)
    }).collect()
}

/// Effect group id PowerPoint gives each kind (it pairs effects with their build entries).
fn grp_of(a: &Anim) -> u32 {
    match a.kind {
        Kind::Pulse | Kind::Spin => 2,
        Kind::Path(..) => 3,
        _ if a.exit => 1,
        _ => 0,
    }
}

/// The clicks of one sequence; `interactive`: started by a click on a shape.
fn pptx_clicks(v: &[(Anim, u32)], n: &mut u32, interactive: bool) -> String {
    let anims: Vec<Anim> = v.iter().map(|x| x.0).collect();
    let mut clics: Vec<Vec<(u32, String)>> = vec![];
    let (mut begin, mut end) = (0u32, 0u32);
    for ((a, spid), (click, group)) in v.iter().zip(grouping(&anims)) {
        let kind = match (a.start, click) {
            (Start::With, false) => "withEffect",
            (Start::After, false) => "afterEffect",
            (Start::With, true) if !interactive => "withEffect",
            (Start::After, true) if !interactive => "afterEffect",
            _ => "clickEffect",
        };
        if click {
            clics.push(vec![]);
            (begin, end) = (0, 0);
        }
        let c = clics.last_mut().expect("click");
        if group {
            begin = if click { 0 } else { end };
            c.push((begin, String::new()));
        }
        end = end.max(begin.saturating_add(a.delay_ms.min(MAX_MS)).saturating_add(a.dur_ms.min(MAX_MS)));
        let e = pptx_effect(a, *spid, kind, n);
        if let Some(g) = c.last_mut() {
            g.1 += &e;
        }
    }
    let mut s = String::new();
    for (k, c) in clics.into_iter().enumerate() {
        let auto = if k == 0 && !interactive && anims[0].start != Start::Click { "<p:cond evt=\"onBegin\" delay=\"0\"><p:tn val=\"2\"/></p:cond>" } else { "" };
        let wait = if interactive { "0" } else { "indefinite" };
        let _ = write!(s, "<p:par><p:cTn id=\"{}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{wait}\"/>{auto}</p:stCondLst><p:childTnLst>", n);
        *n += 1;
        for (begin, g) in c {
            let _ = write!(s, "<p:par><p:cTn id=\"{n}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{begin}\"/></p:stCondLst><p:childTnLst>{g}</p:childTnLst></p:cTn></p:par>");
            *n += 1;
        }
        s += "</p:childTnLst></p:cTn></p:par>";
    }
    s
}

/// `p:timing` of a slide, with its shapes renamed by `ids` (model id to `cNvPr` id); empty if
/// there is nothing to animate.
pub fn to_pptx(v: &[Anim], ids: &HashMap<u32, u32>) -> String {
    let v: Vec<(Anim, u32)> = v.iter().filter_map(|a| Some((*a, *ids.get(&a.target)?))).filter(|(a, _)| a.trigger.is_none_or(|t| ids.contains_key(&t))).take(MAX).collect();
    if v.is_empty() {
        return String::new();
    }
    // `cTn` 1 is the root, 2 the main sequence.
    let mut n = 3u32;
    let main: Vec<(Anim, u32)> = v.iter().filter(|x| x.0.trigger.is_none()).copied().collect();
    let mut s = String::from("<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><p:childTnLst>");
    if !main.is_empty() {
        let clicks = pptx_clicks(&main, &mut n, false);
        let _ = write!(s, "<p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>{clicks}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt=\"onPrev\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt=\"onNext\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq>");
    }
    let mut order: Vec<u32> = vec![];
    for t in v.iter().filter_map(|x| x.0.trigger) {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    for t in order {
        let mine: Vec<(Anim, u32)> = v.iter().filter(|x| x.0.trigger == Some(t)).copied().collect();
        let id = n;
        n += 1;
        let clicks = pptx_clicks(&mine, &mut n, true);
        let cond = format!("<p:cond evt=\"onClick\" delay=\"0\"><p:tgtEl><p:spTgt spid=\"{}\"/></p:tgtEl></p:cond>", ids[&t]);
        let _ = write!(s, "<p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"{id}\" restart=\"whenNotActive\" fill=\"hold\" evtFilter=\"cancelBubble\" nodeType=\"interactiveSeq\"><p:stCondLst>{cond}</p:stCondLst><p:endSync evt=\"end\" delay=\"0\"><p:rtn val=\"all\"/></p:endSync><p:childTnLst>{clicks}</p:childTnLst></p:cTn><p:nextCondLst>{cond}</p:nextCondLst></p:seq>");
    }
    s += "</p:childTnLst></p:cTn></p:par></p:tnLst>";
    // Texts built paragraph by paragraph say so in the build list.
    let mut built: Vec<(u32, u32)> = v.iter().filter(|x| x.0.para.is_some()).map(|x| (x.1, grp_of(&x.0))).collect();
    built.sort_unstable();
    built.dedup();
    if !built.is_empty() {
        s += "<p:bldLst>";
        for (spid, g) in built {
            let _ = write!(s, "<p:bldP spid=\"{spid}\" grpId=\"{g}\" build=\"p\"/>");
        }
        s += "</p:bldLst>";
    }
    s += "</p:timing>";
    s
}

// ---------- ODP ----------

fn odp_time(s: Option<&str>) -> u32 {
    s.and_then(super::read_odp::duration_ms).unwrap_or(0).min(MAX_MS)
}
fn odp_side(sub: Option<&str>, default: Side) -> Side {
    match sub {
        Some("from-left") => Side::Left,
        Some("from-right") => Side::Right,
        Some("from-top") => Side::Top,
        Some("from-bottom") => Side::Bottom,
        _ => default,
    }
}
/// Kind of a LibreOffice preset, whether it is an exit and whether it is exact.
fn odp_kind(ef: &El) -> Option<(Kind, bool, bool)> {
    let id = ef.attr("presentation:preset-id").unwrap_or("");
    let sub = ef.attr("presentation:preset-sub-type");
    match ef.attr("presentation:preset-class") {
        Some("emphasis") => {
            let rotates = id.contains("spin") || ef.elems().any(|b| b.is("anim:animateTransform") && b.attr("svg:type") == Some("rotate"));
            Some((if rotates { Kind::Spin } else { Kind::Pulse }, false, matches!(id, "ooo-emphasis-spin" | "ooo-emphasis-flash-bulb")))
        }
        Some("motion-path") => {
            let d = ef.find("anim:animateMotion").and_then(|m| m.attr("svg:path")).and_then(path_end)?;
            Some((Kind::Path(d.0, d.1), false, true))
        }
        Some(c @ ("entrance" | "exit")) => {
            let exit = c == "exit";
            let name = id.strip_prefix(if exit { "ooo-exit-" } else { "ooo-entrance-" }).unwrap_or(id);
            Some(match name {
                "appear" | "disappear" => (Kind::Appear, exit, true),
                "fade-in" | "fade-out" => (Kind::Fade, exit, true),
                "fly-in" | "fly-out" => (Kind::Fly(odp_side(sub, Side::Bottom)), exit, true),
                "fly-in-slow" | "fly-out-slow" => (Kind::Fly(odp_side(sub, Side::Bottom)), exit, false),
                "wipe" => (Kind::Wipe(odp_side(sub, Side::Bottom)), exit, true),
                "zoom" | "fade-in-and-zoom" | "fade-out-and-zoom" => (Kind::Zoom, exit, true),
                n if n.contains("zoom") => (Kind::Zoom, exit, false),
                _ => (Kind::Fade, exit, false),
            })
        }
        _ => None,
    }
}

/// Shape id of a trigger: `id4.click` or `id4.click+0s`.
fn odp_trigger(begin: Option<&str>) -> Option<&str> {
    let b = begin?.trim();
    let (id, rest) = b.split_once('.')?;
    (rest.starts_with("click") && !id.is_empty()).then_some(id)
}

/// The effects of an ODP page (main sequence, then triggers), with its shapes named through
/// `id` and its paragraphs through `para` (to the shape and the paragraph's position); the flag
/// says some effect was approximated or left out.
pub fn from_odp(page: &El, id: &dyn Fn(&str) -> u32, para: &dyn Fn(&str) -> Option<(u32, u32)>) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut approx = false;
    let Some(root) = page.all_items("anim:par").find(|a| a.attr("presentation:node-type") == Some("timing-root")) else { return (v, approx) };
    let seqs: Vec<&El> = root.elems().filter(|e| e.is("anim:seq")).collect();
    let main = seqs.iter().filter(|s| s.attr("presentation:node-type") == Some("main-sequence"));
    let interactive = seqs.iter().filter(|s| s.attr("presentation:node-type") == Some("interactive-sequence"));
    approx |= seqs.iter().any(|s| !matches!(s.attr("presentation:node-type"), Some("main-sequence" | "interactive-sequence")));
    for (s, is_main) in main.map(|s| (s, true)).chain(interactive.map(|s| (s, false))) {
        // A trigger names its shape on the sequence or on its clicks.
        let seq_trigger = odp_trigger(s.attr("smil:begin"));
        for click in s.all_items("anim:par") {
            let trigger = if is_main {
                None
            } else {
                match odp_trigger(click.attr("smil:begin")).or(seq_trigger) {
                    Some(t) => Some(id(t)),
                    None => {
                        approx = true;
                        continue;
                    }
                }
            };
            for (g, group) in click.all_items("anim:par").enumerate() {
                for (j, ef) in group.all_items("anim:par").enumerate() {
                    let Some((kind, exit, exact)) = odp_kind(ef) else {
                        approx = true;
                        continue;
                    };
                    approx |= !exact;
                    let start = match ef.attr("presentation:node-type") {
                        Some("with-previous") => Start::With,
                        Some("after-previous") => Start::After,
                        Some("on-click") => Start::Click,
                        // By where it is, when it does not say.
                        _ if g == 0 && j == 0 => Start::Click,
                        _ if j == 0 => Start::After,
                        _ => Start::With,
                    };
                    let mut dur = 0u32;
                    let mut target = None;
                    for b in ef.elems() {
                        let d = odp_time(b.attr("smil:dur")) * if b.attr("smil:autoReverse") == Some("true") { 2 } else { 1 };
                        dur = dur.max(odp_time(b.attr("smil:begin")).saturating_add(d));
                        target = target.or(b.attr("smil:targetElement"));
                    }
                    let Some(t) = target else { continue };
                    let (target, para) = match para(t) {
                        Some((shape, k)) => (shape, Some(k)),
                        None => (id(t), None),
                    };
                    if v.len() < MAX {
                        v.push(Anim { target, kind, exit, start, delay_ms: odp_time(ef.attr("smil:begin")), dur_ms: dur.min(MAX_MS), para, trigger });
                    }
                }
            }
        }
    }
    (v, approx)
}

fn secs(ms: u32) -> String {
    let s = format!("{:.3}", ms as f64 / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}s")
}
fn odp_sub(s: Side) -> &'static str {
    match s {
        Side::Left => "from-left",
        Side::Right => "from-right",
        Side::Top => "from-top",
        Side::Bottom => "from-bottom",
    }
}

/// One effect of LibreOffice, as it writes its presets.
fn odp_effect(a: &Anim, t: &str, start: &str) -> String {
    let dur = secs(a.dur_ms.max(1));
    let exit = a.exit && !a.kind.emphasis();
    let vis = |begin: &str| format!("<anim:set smil:begin=\"{begin}\" smil:dur=\"0.001s\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:attributeName=\"visibility\" smil:to=\"{}\"/>", if exit { "hidden" } else { "visible" });
    let at_end = secs(a.dur_ms.saturating_sub(1));
    let wrap = |body: String| if exit { format!("{body}{}", vis(&at_end)) } else { format!("{}{body}", vis("0s")) };
    let animate = |attr: &str, values: &str| format!("<anim:animate smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:attributeName=\"{attr}\" smil:values=\"{values}\" smil:keyTimes=\"0;1\"/>");
    let mode = if exit { " smil:mode=\"out\"" } else { "" };
    let filter = |kind: &str, sub: &str, reverse: bool| format!("<anim:transitionFilter smil:dur=\"{dur}\" smil:targetElement=\"{t}\" smil:type=\"{kind}\" smil:subtype=\"{sub}\"{mode}{}/>", if reverse { " smil:direction=\"reverse\"" } else { "" });
    let (class, preset, sub, body): (&str, String, Option<&str>, String) = match a.kind {
        Kind::Appear => ("", if exit { "disappear" } else { "appear" }.into(), None, wrap(String::new())),
        Kind::Fade => ("", if exit { "fade-out" } else { "fade-in" }.into(), None, wrap(filter("fade", "crossfade", false))),
        Kind::Fly(s) => {
            let outside = match s {
                Side::Left => "0-width/2",
                Side::Right => "1+width/2",
                Side::Top => "0-height/2",
                Side::Bottom => "1+height/2",
            };
            let (moves, still) = if matches!(s, Side::Left | Side::Right) { ("x", "y") } else { ("y", "x") };
            let values = if exit { format!("{moves};{outside}") } else { format!("{outside};{moves}") };
            let m = format!("{}{}", animate(moves, &values), animate(still, &format!("{still};{still}")));
            ("", if exit { "fly-out" } else { "fly-in" }.into(), Some(odp_sub(s)), wrap(m))
        }
        Kind::Wipe(s) => {
            let (sub, reverse) = match s {
                Side::Left => ("leftToRight", false),
                Side::Right => ("leftToRight", true),
                Side::Top => ("topToBottom", false),
                Side::Bottom => ("topToBottom", true),
            };
            ("", "wipe".into(), Some(odp_sub(s)), wrap(filter("barWipe", sub, reverse)))
        }
        Kind::Zoom => {
            let (w, h) = if exit { ("width;0", "height;0") } else { ("0;width", "0;height") };
            let m = format!("{}{}{}", animate("width", w), animate("height", h), filter("fade", "crossfade", false));
            ("", if exit { "fade-out-and-zoom" } else { "fade-in-and-zoom" }.into(), Some("in"), wrap(m))
        }
        Kind::Pulse => ("emphasis", "ooo-emphasis-flash-bulb".into(), None, format!("<anim:animateTransform smil:dur=\"{}\" smil:fill=\"hold\" smil:autoReverse=\"true\" smil:targetElement=\"{t}\" smil:by=\"0.05,0.05\" smil:attributeName=\"transform\" svg:type=\"scale\"/>", secs((a.dur_ms / 2).max(1)))),
        Kind::Spin => ("emphasis", "ooo-emphasis-spin".into(), None, format!("<anim:animateTransform smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:by=\"360\" smil:attributeName=\"transform\" svg:type=\"rotate\"/>")),
        Kind::Path(x, y) => {
            let side = if x.abs() >= y.abs() { if x < 0 { "left" } else { "right" } } else if y < 0 { "up" } else { "down" };
            ("motion-path", format!("ooo-motionpath-{side}"), None, format!("<anim:animateMotion smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" svg:path=\"M 0 0 L {} {}\"/>", x as f64 / 1000., y as f64 / 1000.))
        }
    };
    let (class, preset) = match class {
        "" if exit => ("exit", format!("ooo-exit-{preset}")),
        "" => ("entrance", format!("ooo-entrance-{preset}")),
        c => (c, preset),
    };
    let sub = sub.map(|s| format!(" presentation:preset-sub-type=\"{s}\"")).unwrap_or_default();
    format!("<anim:par smil:begin=\"{}\" smil:fill=\"hold\" presentation:node-type=\"{start}\" presentation:preset-class=\"{class}\" presentation:preset-id=\"{preset}\"{sub}>{body}</anim:par>", secs(a.delay_ms.min(MAX_MS)))
}

/// Name of a paragraph of a shape named `shape` (its `xml:id`).
pub fn para_id(shape: &str, k: u32) -> String {
    format!("{shape}p{k}")
}

/// The clicks of one sequence; `trigger`: the shape whose click plays them.
fn odp_clicks(v: &[(Anim, String)], trigger: Option<&str>) -> String {
    let anims: Vec<Anim> = v.iter().map(|x| x.0).collect();
    let mut s = String::new();
    let (mut begin, mut end) = (0u32, 0u32);
    let mut opened = (false, false);
    for ((a, t), (click, group)) in v.iter().zip(grouping(&anims)) {
        if group && opened.1 {
            s += "</anim:par>";
        }
        if click && opened.0 {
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
            (begin, end) = (0, 0);
        }
        if group {
            begin = if click { 0 } else { end };
            let _ = write!(s, "<anim:par smil:begin=\"{}\" smil:fill=\"hold\">", secs(begin));
        }
        opened = (true, true);
        end = end.max(begin.saturating_add(a.delay_ms.min(MAX_MS)).saturating_add(a.dur_ms.min(MAX_MS)));
        let start = match a.start {
            Start::With if !click => "with-previous",
            Start::After if !click => "after-previous",
            Start::With if trigger.is_none() => "with-previous",
            Start::After if trigger.is_none() => "after-previous",
            _ => "on-click",
        };
        s += &odp_effect(a, t, start);
    }
    s += "</anim:par></anim:par>";
    s
}

/// The sequences of an ODP page, with each shape named by `id`; empty if there is nothing.
pub fn to_odp(v: &[Anim], id: &dyn Fn(u32) -> Option<String>) -> String {
    let v: Vec<(Anim, String)> = v
        .iter()
        .filter(|a| a.trigger.is_none_or(|t| id(t).is_some()))
        .filter_map(|a| {
            let s = id(a.target)?;
            Some((*a, a.para.map_or(s.clone(), |k| para_id(&s, k))))
        })
        .take(MAX)
        .collect();
    if v.is_empty() {
        return String::new();
    }
    let main: Vec<(Anim, String)> = v.iter().filter(|x| x.0.trigger.is_none()).cloned().collect();
    let mut s = String::new();
    if !main.is_empty() {
        let _ = write!(s, "<anim:seq smil:dur=\"indefinite\" presentation:node-type=\"main-sequence\">{}</anim:seq>", odp_clicks(&main, None));
    }
    let mut order: Vec<u32> = vec![];
    for t in v.iter().filter_map(|x| x.0.trigger) {
        if !order.contains(&t) {
            order.push(t);
        }
    }
    for t in order {
        let mine: Vec<(Anim, String)> = v.iter().filter(|x| x.0.trigger == Some(t)).cloned().collect();
        let Some(tr) = id(t) else { continue };
        let _ = write!(s, "<anim:seq smil:fill=\"hold\" smil:restart=\"whenNotActive\" smil:endsync=\"all\" presentation:node-type=\"interactive-sequence\">{}</anim:seq>", odp_clicks(&mine, Some(&tr)));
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
