//! Click animations: the common entrance, emphasis, exit and motion path effects are read for the
//! slideshow and can be added from the editor, starting on click, with the previous effect or
//! after it; deleting shapes drops the effects that pointed at them, because PowerPoint reports
//! as damaged a file that animates missing shapes.
use crate::transition::Direction;
use ooxml::tree::{insert, Tree, Elem, Child};
use std::collections::{BTreeMap, BTreeSet};

/// At most this many click steps per slide.
const MAX_STEPS: usize = 500;

/// How a shape comes in or goes out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effect {
    #[default]
    Appear,
    Fade,
    /// Flies in from that side (or out towards it).
    FlyIn(Direction),
    /// Uncovered from that side.
    Wipe(Direction),
    Zoom,
    /// Emphasis: grows a little and back.
    Pulse,
    /// Emphasis: one full turn.
    Rotate,
    /// Motion path in a straight line, in thousandths of the slide's width and height.
    MotionPath(i16, i16),
}
impl Effect {
    /// Emphasis and motion paths: they do not show or hide the shape.
    pub fn emphasis(self) -> bool {
        matches!(self, Effect::Pulse | Effect::Rotate | Effect::MotionPath(..))
    }
    fn class(self, output: bool) -> &'static str {
        match self {
            Effect::Pulse | Effect::Rotate => "emph",
            Effect::MotionPath(..) => "path",
            _ if output => "exit",
            _ => "entr",
        }
    }
}
/// When an effect starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    #[default]
    Click,
    WithPrevious,
    AfterPrevious,
}
/// One shape's effect within a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation {
    /// Top-level shape tree id.
    pub id: u32,
    pub effect: Effect,
    /// Exit instead of entrance.
    pub output: bool,
    pub start: Start,
    /// Within its click, how many "after previous" waits come before it.
    pub phase: u8,
    /// When it starts, in milliseconds from its click, and how long it lasts.
    pub ini_ms: u32,
    pub dur_ms: u32,
    /// Only this paragraph of the shape's text (text built paragraph by paragraph).
    pub para: Option<u32>,
}
/// What happens on each click.
pub type Steps = Vec<Vec<Animation>>;

/// Effects offered in the editor: name, effect.
pub const EFFECTS: [(&str, Effect); 5] = [("Aparecer", Effect::Appear), ("Desvanecer", Effect::Fade), ("Volar", Effect::FlyIn(Direction::Down)), ("Barrido", Effect::Wipe(Direction::Left)), ("Zoom", Effect::Zoom)];
/// Emphasis and motion paths offered in the editor.
pub const EMPHASIS: [(&str, Effect); 6] = [
    ("Pulso", Effect::Pulse),
    ("Girar", Effect::Rotate),
    ("Trayectoria a la derecha", Effect::MotionPath(250, 0)),
    ("Trayectoria a la izquierda", Effect::MotionPath(-250, 0)),
    ("Trayectoria hacia abajo", Effect::MotionPath(0, 250)),
    ("Trayectoria hacia arriba", Effect::MotionPath(0, -250)),
];

/// Side from a PowerPoint preset subtype (1 top, 2 right, 4 bottom, 8 left).
fn side(sub: Option<&str>, default: Direction) -> Direction {
    match sub.and_then(|s| s.parse::<u32>().ok()) {
        Some(1) => Direction::Up,
        Some(2) => Direction::Right,
        Some(4) => Direction::Down,
        Some(8) => Direction::Left,
        _ => default,
    }
}
fn subtype(d: Direction) -> u32 {
    match d {
        Direction::Up => 1,
        Direction::Right => 2,
        Direction::Down => 4,
        Direction::Left => 8,
    }
}
/// End point of a motion path (`M 0 0 L 0.25 0 E`), in thousandths of the slide.
fn path_end(d: &str) -> Option<(i16, i16)> {
    let n: Vec<f32> = d.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).collect();
    let (x, y) = (n.get(n.len().checked_sub(2)?)?, n.last()?);
    let c = |v: f32| (v * 1000.).round().clamp(-30000., 30000.) as i16;
    Some((c(*x), c(*y)))
}
/// The effect of a preset, or `None` for what is not one of ours.
pub(crate) fn effect_of(c: &Elem) -> Option<(Effect, bool)> {
    let output = match c.attr("presetClass").as_deref() {
        Some("entr") => false,
        Some("exit") => true,
        Some("emph") => {
            // By what it does: a turn, or else a pulse (its look in the show).
            let mut rotates = false;
            c.walk(&mut |e| rotates |= e.is("animRot"));
            return Some((if rotates { Effect::Rotate } else { Effect::Pulse }, false));
        }
        Some("path") => {
            let mut end = None;
            c.walk(&mut |e| {
                if end.is_none() && e.is("animMotion") {
                    end = e.attr("path").and_then(|d| path_end(&d));
                }
            });
            return end.map(|(x, y)| (Effect::MotionPath(x, y), false));
        }
        _ => return None,
    };
    let sub = c.attr("presetSubtype");
    let e = match c.attr("presetID").and_then(|p| p.parse::<u32>().ok()) {
        Some(2 | 7 | 12) => Effect::FlyIn(side(sub.as_deref(), Direction::Down)),
        Some(22) => Effect::Wipe(side(sub.as_deref(), Direction::Left)),
        Some(23 | 53 | 31) => Effect::Zoom,
        Some(10 | 9 | 16 | 17 | 18 | 3 | 4 | 5 | 6 | 8 | 13 | 14 | 21 | 26) => Effect::Fade,
        _ => Effect::Appear,
    };
    Some((e, output))
}

/// `cNvPr` ids inside each top-level shape, mapped to that shape's tree id.
pub(crate) fn shapes(root: &Elem) -> BTreeMap<String, u32> {
    let mut m = BTreeMap::new();
    let Some(t) = root.child("cSld").and_then(|c| c.child("spTree")) else { return m };
    for f in t.elems().filter(|e| !e.is("nvGrpSpPr") && !e.is("grpSpPr")) {
        f.walk(&mut |e| {
            if e.is("cNvPr") {
                if let Some(id) = e.attr("id") {
                    m.entry(id).or_insert(f.id);
                }
            }
        });
    }
    m
}

pub(crate) fn spids(e: &Elem) -> Vec<String> {
    let mut v = vec![];
    e.walk(&mut |x| {
        if x.is("spTgt") {
            v.extend(x.attr("spid"));
        }
    });
    v
}

/// Main sequence: the one that advances on clicks.
pub(crate) fn primary(root: &Elem) -> Option<&Elem> {
    let mut r = None;
    root.child("timing")?.walk(&mut |e| {
        if r.is_none() && e.is("seq") && e.child("cTn").is_some_and(|c| c.attr("nodeType").as_deref() == Some("mainSeq")) {
            r = Some(e);
        }
    });
    r
}

/// Effects in click order.
pub fn effects(root: &Elem) -> Steps {
    let Some(seq) = primary(root) else { return vec![] };
    let mapping = shapes(root);
    seq.child("cTn").and_then(|c| c.child("childTnLst")).map_or(vec![], |l| steps_of(l, &mapping))
}

/// Interactive sequences: effects that start on a click on a shape (their trigger), as
/// (trigger's top-level tree id, its clicks). Each click on the trigger plays its next click.
pub fn triggers(root: &Elem) -> Vec<(u32, Steps)> {
    let mapping = shapes(root);
    let mut v = vec![];
    let Some(tm) = root.child("timing") else { return v };
    tm.walk(&mut |e| {
        if v.len() >= 64 || !e.is("seq") {
            return;
        }
        let Some(c) = e.child("cTn") else { return };
        let Some(t) = trigger_of(e).and_then(|s| mapping.get(&s)) else { return };
        let steps = c.child("childTnLst").map_or(vec![], |l| steps_of(l, &mapping));
        if !steps.is_empty() {
            v.push((*t, steps));
        }
    });
    v
}

/// `cNvPr` id of the shape whose click starts an interactive sequence.
pub(crate) fn trigger_of(seq: &Elem) -> Option<String> {
    let c = seq.child("cTn").filter(|c| c.attr("nodeType").as_deref() == Some("interactiveSeq"))?;
    let cond = c.child("stCondLst")?.elems().find(|x| x.is("cond") && x.attr("evt").as_deref() == Some("onClick"))?;
    cond.child("tgtEl")?.child("spTgt")?.attr("spid")
}

/// Different targets kept for one effect: more than any slide has shapes and paragraphs.
const MAX_TARGETS: usize = 10_000;

/// Shapes (`cNvPr` ids) an effect animates, with the paragraph when it is only one of them.
pub(crate) fn targets_of(e: &Elem) -> Vec<(String, Option<u32>)> {
    let mut v = vec![];
    // Seen ones in a set: a file may repeat the same target hundreds of thousands of times.
    let mut seen = std::collections::HashSet::new();
    e.walk(&mut |x| {
        if x.is("spTgt") && v.len() < MAX_TARGETS {
            if let Some(s) = x.attr("spid") {
                let para = x.child("txEl").and_then(|t| t.child("pRg")).and_then(|r| r.attr("st")).and_then(|n| n.parse::<u32>().ok()).map(|n| n.min(100_000));
                if seen.insert((s.clone(), para)) {
                    v.push((s, para));
                }
            }
        }
    });
    v
}

/// The clicks of a sequence's list.
fn steps_of(list: &Elem, mapping: &BTreeMap<String, u32>) -> Steps {
    let mut views = BTreeSet::new();
    let mut steps = vec![];
    for click in list.elems().filter(|e| e.is("par")).take(MAX_STEPS) {
        let mut step = vec![];
        let mut phase = 0u8;
        // Groups of the click, each starting at its own delay; a click without them is one group.
        let groups: Vec<&Elem> = children_of(click).map(|l| para_children(l).collect()).filter(|v: &Vec<&Elem>| !v.is_empty()).unwrap_or_else(|| vec![click]);
        for g in groups {
            let base = if std::ptr::eq(g, click) { 0 } else { delay(g) };
            g.walk(&mut |e| {
                let Some(c) = e.child("cTn").filter(|_| e.is("par")) else { return };
                let Some((effect, output)) = effect_of(c) else { return };
                let start = match c.attr("nodeType").as_deref() {
                    Some("withEffect") => Start::WithPrevious,
                    Some("afterEffect") => Start::AfterPrevious,
                    _ => Start::Click,
                };
                if start == Start::AfterPrevious && !step.is_empty() {
                    phase = phase.saturating_add(1).min(20);
                }
                let ini_ms = if std::ptr::eq(e, g) { base } else { base.saturating_add(delay(e)) };
                let dur_ms = duration(e);
                for (s, para) in targets_of(e) {
                    if let Some(id) = mapping.get(&s) {
                        // One entrance and one exit per shape: later ones would contradict them.
                        if effect.emphasis() || views.insert((*id, para, output)) {
                            step.push(Animation { id: *id, effect, output, start, phase, ini_ms, dur_ms, para });
                        }
                    }
                }
            });
        }
        if !step.is_empty() {
            steps.push(step);
        }
    }
    steps
}

/// Delay of a timing node (`para` or `cTn` holder), in milliseconds, if it is a number.
pub(crate) fn delay(para: &Elem) -> u32 {
    para.child("cTn").and_then(|c| c.child("stCondLst")).and_then(|c| c.child("cond")).and_then(|c| c.attr("delay")).and_then(|d| d.parse::<u32>().ok()).unwrap_or(0).min(600_000)
}
/// How long an effect lasts once started: its longest behaviour (twice if it goes back).
pub(crate) fn duration(ef: &Elem) -> u32 {
    let Some(l) = ef.child("cTn").and_then(|c| c.child("childTnLst")) else { return 0 };
    let num = |e: &Elem, k: &str| e.attr(k).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0).min(600_000);
    let mut end = 0u32;
    l.walk(&mut |e| {
        if e.is("cTn") {
            let d = num(e, "dur") * if e.attr("autoRev").as_deref() == Some("1") { 2 } else { 1 };
            let r = e.child("stCondLst").and_then(|c| c.child("cond")).map_or(0, |c| num(c, "delay"));
            end = end.max(d + r);
        }
    });
    end
}

/// Whether a shape is visible after `click` clicks of these steps.
pub fn visible(steps: &Steps, id: u32, click: usize) -> bool {
    visible_part(steps, id, None, click)
}
/// The same for one paragraph of its text (`None`: the shape as a whole).
pub fn visible_part(steps: &Steps, id: u32, para: Option<u32>, click: usize) -> bool {
    steps.iter().enumerate().all(|(j, p)| p.iter().filter(|a| a.id == id && a.para == para && !a.effect.emphasis()).all(|a| if a.output { j >= click } else { j < click }))
}
/// Paragraphs of a shape that some effect of these steps builds by itself.
pub fn built_paragraphs(steps: &Steps, id: u32) -> BTreeSet<u32> {
    steps.iter().flatten().filter(|a| a.id == id).filter_map(|a| a.para).collect()
}
/// Where the motion paths of the first `click` clicks have taken a shape, in thousandths.
pub fn offset(steps: &Steps, id: u32, click: usize) -> (i32, i32) {
    let mut d = (0, 0);
    for a in steps.iter().take(click).flatten().filter(|a| a.id == id) {
        if let Effect::MotionPath(x, y) = a.effect {
            d = (d.0 + x as i32, d.1 + y as i32);
        }
    }
    d
}

/// XML of one click with one effect per shape. `ids`: `cNvPr` ids; `n`: first free `cTn` id.
pub(crate) fn click_xml(p: &str, ids: &[String], effect: Effect, output: bool, n: &mut u32) -> String {
    let mut next = || {
        *n += 1;
        *n - 1
    };
    let (root, group) = (next(), next());
    let mut inside = String::new();
    let class = effect.class(output);
    let vis = if output { "hidden" } else { "visible" };
    let (preset, sub) = match effect {
        Effect::Pulse => (26, 0),
        Effect::Rotate => (8, 0),
        Effect::MotionPath(..) => (42, 0),
        Effect::Appear => (1, 0),
        Effect::Fade => (10, 0),
        Effect::FlyIn(d) => (2, subtype(d)),
        Effect::Wipe(d) => (22, subtype(d)),
        Effect::Zoom => (53, 16),
    };
    for (k, s) in ids.iter().enumerate() {
        let tgt = format!("<{p}:tgtEl><{p}:spTgt spid=\"{s}\"/></{p}:tgtEl>");
        // Exits hide the shape at the end; entrances show it at the start.
        let delay = if output && effect != Effect::Appear { 499 } else { 0 };
        let set = format!("<{p}:set><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"1\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"{delay}\"/></{p}:stCondLst></{p}:cTn>{tgt}<{p}:attrNameLst><{p}:attrName>style.visibility</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:to><{p}:strVal val=\"{vis}\"/></{p}:to></{p}:set>", next());
        let anim = |attr: &str, de: &str, a: &str, id: u32| format!("<{p}:anim calcmode=\"lin\" valueType=\"num\"><{p}:cBhvr additive=\"base\"><{p}:cTn id=\"{id}\" dur=\"500\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>{attr}</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:tavLst><{p}:tav tm=\"0\"><{p}:val><{p}:strVal val=\"{de}\"/></{p}:val></{p}:tav><{p}:tav tm=\"100000\"><{p}:val><{p}:strVal val=\"{a}\"/></{p}:val></{p}:tav></{p}:tavLst></{p}:anim>");
        let filter = |f: &str, id: u32| format!("<{p}:animEffect transition=\"{}\" filter=\"{f}\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"500\"/>{tgt}</{p}:cBhvr></{p}:animEffect>", if output { "out" } else { "in" });
        let body = match effect {
            Effect::Pulse => format!("<{p}:animScale><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"250\" autoRev=\"1\" fill=\"hold\"/>{tgt}</{p}:cBhvr><{p}:by x=\"105000\" y=\"105000\"/></{p}:animScale>", next()),
            Effect::Rotate => format!("<{p}:animRot by=\"21600000\"><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"2000\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>r</{p}:attrName></{p}:attrNameLst></{p}:cBhvr></{p}:animRot>", next()),
            Effect::MotionPath(x, y) => format!(
                "<{p}:animMotion origin=\"layout\" path=\"M 0 0 L {} {} E\" pathEditMode=\"relative\" ptsTypes=\"\"><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"2000\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>ppt_x</{p}:attrName><{p}:attrName>ppt_y</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:rCtr x=\"{}\" y=\"{}\"/></{p}:animMotion>",
                x as f32 / 1000.,
                y as f32 / 1000.,
                next(),
                x as i32 * 50,
                y as i32 * 50
            ),
            Effect::Appear => set.clone(),
            Effect::Fade => {
                let f = filter("fade", next());
                if output { format!("{f}{set}") } else { format!("{set}{f}") }
            }
            Effect::FlyIn(d) => {
                let outside = match d {
                    Direction::Left => ("ppt_x", "0-#ppt_w/2"),
                    Direction::Right => ("ppt_x", "1+#ppt_w/2"),
                    Direction::Up => ("ppt_y", "0-#ppt_h/2"),
                    Direction::Down => ("ppt_y", "1+#ppt_h/2"),
                };
                let (other, still) = if outside.0 == "ppt_x" { ("ppt_y", "#ppt_y") } else { ("ppt_x", "#ppt_x") };
                let is_own = format!("#{}", outside.0);
                let (a, b) = if output { (is_own.as_str(), outside.1) } else { (outside.1, is_own.as_str()) };
                let m = format!("{}{}", anim(outside.0, a, b, next()), anim(other, still, still, next()));
                if output { format!("{m}{set}") } else { format!("{set}{m}") }
            }
            Effect::Wipe(d) => {
                // The filter names the side it comes from, as PowerPoint and LibreOffice read it.
                let f = match d {
                    Direction::Left => "wipe(left)",
                    Direction::Right => "wipe(right)",
                    Direction::Up => "wipe(up)",
                    Direction::Down => "wipe(down)",
                };
                let f = filter(f, next());
                if output { format!("{f}{set}") } else { format!("{set}{f}") }
            }
            Effect::Zoom => {
                let (a, b) = if output { (("#ppt_w", "0"), ("#ppt_h", "0")) } else { (("0", "#ppt_w"), ("0", "#ppt_h")) };
                let m = format!("{}{}{}", anim("ppt_w", a.0, a.1, next()), anim("ppt_h", b.0, b.1, next()), filter("fade", next()));
                if output { format!("{m}{set}") } else { format!("{set}{m}") }
            }
        };
        let kind = if k == 0 { "clickEffect" } else { "withEffect" };
        let grp = match class {
            "entr" => 0,
            "exit" => 1,
            "emph" => 2,
            _ => 3,
        };
        inside += &format!("<{p}:par><{p}:cTn id=\"{}\" presetID=\"{preset}\" presetClass=\"{class}\" presetSubtype=\"{sub}\" fill=\"hold\" grpId=\"{grp}\" nodeType=\"{kind}\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{body}</{p}:childTnLst></{p}:cTn></{p}:par>", next());
    }
    format!("<{p}:par><{p}:cTn id=\"{root}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/></{p}:stCondLst><{p}:childTnLst><{p}:par><{p}:cTn id=\"{group}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{inside}</{p}:childTnLst></{p}:cTn></{p}:par></{p}:childTnLst></{p}:cTn></{p}:par>")
}

/// New `cTn` ids one edit of a slide's timing may need, at most.
const ID_ROOM: u32 = 1 << 20;

/// The first free `cTn` id of a slide's timing: one more than the largest. An error when the
/// ids are so large that new ones would not fit in 32 bits (only a broken file has them).
pub(crate) fn first_free_id(root: &Elem) -> Result<u32, String> {
    let mut n = 1u32;
    if let Some(t) = root.child("timing") {
        t.walk(&mut |e| {
            if e.is("cTn") {
                n = n.max(e.attr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0).saturating_add(1));
            }
        });
    }
    if n > u32::MAX - ID_ROOM {
        return Err("las animaciones de esta diapositiva tienen identificadores dañados".into());
    }
    Ok(n)
}

/// Adds a click at the end of the main sequence that brings in (or takes out, or emphasises)
/// these shapes, replacing the entrance (or exit) they already had.
pub(crate) fn add(a: &mut Tree, shape_ids: &[u32], effect: Effect, output: bool) -> Result<(), String> {
    let p = a.root.prefix().to_string();
    let t = a.root.child("cSld").and_then(|c| c.child("spTree")).ok_or("diapositiva sin formas")?;
    // cNvPr id and whether it is a shape with text, for the build list.
    let mut ids = vec![];
    for f in t.elems().filter(|f| shape_ids.contains(&f.id)) {
        let c = f.elems().next().and_then(|nv| nv.child("cNvPr")).and_then(|c| c.attr("id"));
        if let Some(c) = c {
            ids.push((c, f.is("sp") && f.child("txBody").is_some()));
        }
    }
    if ids.is_empty() {
        return Err("elige una forma para animarla".into());
    }
    let remove: BTreeSet<String> = ids.iter().map(|x| x.0.clone()).collect();
    // A shape comes in and goes out once; emphasis and paths add up.
    if !effect.emphasis() {
        remove_class(&mut a.root, &remove, Some(effect.class(output)));
    }
    let mut n = first_free_id(&a.root)?;
    let only: Vec<String> = ids.iter().map(|x| x.0.clone()).collect();
    if a.root.child("timing").is_none() {
        let mut n = n.max(3);
        let click = click_xml(&p, &only, effect, output, &mut n);
        let s = format!("<{p}:timing><{p}:tnLst><{p}:par><{p}:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><{p}:childTnLst><{p}:seq concurrent=\"1\" nextAc=\"seek\"><{p}:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><{p}:childTnLst>{click}</{p}:childTnLst></{p}:cTn><{p}:prevCondLst><{p}:cond evt=\"onPrev\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:prevCondLst><{p}:nextCondLst><{p}:cond evt=\"onNext\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:nextCondLst></{p}:seq></{p}:childTnLst></{p}:cTn></{p}:par></{p}:tnLst></{p}:timing>");
        let e = a.from_text(&s);
        insert(&mut a.root, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    } else {
        let new = a.from_text(&click_xml(&p, &only, effect, output, &mut n));
        let tm = a.root.child_mut("timing").ok_or("no se puede")?;
        let mut new = Some(new);
        tm.walk_mut(&mut |e| {
            if new.is_none() || !e.is("seq") || !e.child("cTn").is_some_and(|c| c.attr("nodeType").as_deref() == Some("mainSeq")) {
                return;
            }
            if let Some(l) = e.child_mut("cTn").and_then(|c| c.child_mut("childTnLst")) {
                l.children.extend(new.take().map(Child::E));
            }
        });
        if let Some(click) = new {
            // Only trigger sequences so far: the main one goes first in the root.
            let id = n.max(click_max(&click) + 1);
            let text = format!("<{p}:seq concurrent=\"1\" nextAc=\"seek\"><{p}:cTn id=\"{id}\" dur=\"indefinite\" nodeType=\"mainSeq\"><{p}:childTnLst/></{p}:cTn><{p}:prevCondLst><{p}:cond evt=\"onPrev\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:prevCondLst><{p}:nextCondLst><{p}:cond evt=\"onNext\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:nextCondLst></{p}:seq>");
            let mut seq = a.from_text(&text);
            if let Some(l) = seq.child_mut("cTn").and_then(|c| c.child_mut("childTnLst")) {
                l.children.push(Child::E(click));
            }
            let root = a.root.child_mut("timing").and_then(|t| t.child_mut("tnLst")).and_then(|l| l.child_mut("par")).and_then(children_of_mut).ok_or("esta diapositiva tiene animaciones que aquí no se saben cambiar")?;
            root.children.insert(0, Child::E(seq));
        }
    }
    // Shapes with text are built as one piece, as PowerPoint writes them.
    crate::animation_pane::sync_build_list(a);
    Ok(())
}

/// Changes when the last effect of a shape starts: on its own click, with the effect before it
/// or after it. Joining the previous effect moves it to the end of that click.
pub(crate) fn set_start(a: &mut Tree, shape: u32, start: Start) -> Result<(), String> {
    let p = a.root.prefix().to_string();
    let t = a.root.child("cSld").and_then(|c| c.child("spTree")).ok_or("diapositiva sin formas")?;
    let cid = ids_of(t, &[shape]);
    a.root.child("timing").ok_or("esa forma no tiene animación")?;
    let mut n = first_free_id(&a.root)?;
    let list = main_list(&mut a.root).ok_or("esta diapositiva tiene animaciones que aquí no se saben cambiar")?;
    // The last effect of the shape: click, group and effect positions.
    let mut position = None;
    for (k, click) in para_children(list).enumerate() {
        for (g, group) in children_of(click).into_iter().flat_map(para_children).enumerate() {
            for (j, ef) in children_of(group).into_iter().flat_map(para_children).enumerate() {
                if ef.child("cTn").is_some_and(|c| c.attr("presetClass").is_some()) && spids(ef).iter().any(|s| cid.contains(s)) {
                    position = Some((k, g, j));
                }
            }
        }
    }
    let (k, g, j) = position.ok_or("esa forma no tiene animación")?;
    let first = g == 0 && j == 0;
    if start != Start::Click && first && k == 0 {
        return Err("es el primer efecto: no hay otro antes".into());
    }
    // Take it out, and whatever is left empty.
    let ef = {
        let click = nth_para_mut(list, k).ok_or("no se puede")?;
        let group = nth_para_mut(children_of_mut(click).ok_or("no se puede")?, g).ok_or("no se puede")?;
        let l = children_of_mut(group).ok_or("no se puede")?;
        remove_par(l, j).ok_or("no se puede")?
    };
    let click = nth_para_mut(list, k).ok_or("no se puede")?;
    let groups = children_of_mut(click).ok_or("no se puede")?;
    if nth_para_mut(groups, g).and_then(children_of_mut).is_some_and(|l| para_children(l).next().is_none()) {
        remove_par(groups, g);
    }
    let empty_click = para_children(groups).next().is_none();
    if empty_click {
        remove_par(list, k);
    }
    let kind = match start {
        Start::Click => "clickEffect",
        Start::WithPrevious => "withEffect",
        Start::AfterPrevious => "afterEffect",
    };
    let mut ef = ef;
    if let Some(c) = ef.child_mut("cTn") {
        c.set_attr("nodeType", kind);
    }
    let mut next = || {
        n += 1;
        n - 1
    };
    match start {
        Start::Click => {
            let target = if empty_click { k } else { k + 1 };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/></{p}:stCondLst><{p}:childTnLst><{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par></{p}:childTnLst></{p}:cTn></{p}:par>", next(), next());
            let mut new = a.from_text(&s);
            put_in_group(&mut new, ef);
            let list = main_list(&mut a.root).ok_or("no se puede")?;
            insert_par(list, target, new);
        }
        Start::WithPrevious | Start::AfterPrevious => {
            // The click before it: the previous one if it opened its own click.
            let target = if first { k - 1 } else { k };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", next());
            let mut new_group = a.from_text(&s);
            let list = main_list(&mut a.root).ok_or("no se puede")?;
            let click = nth_para_mut(list, target).ok_or("no se puede")?;
            let groups = children_of_mut(click).ok_or("no se puede")?;
            let last = para_children(groups).count().checked_sub(1);
            match (start, last) {
                (Start::WithPrevious, Some(u)) => {
                    let l = nth_para_mut(groups, u).and_then(children_of_mut).ok_or("no se puede")?;
                    l.children.push(Child::E(ef));
                }
                _ => {
                    // After the previous group ends.
                    let end = last.and_then(|u| nth_para_mut(groups, u)).map_or(0, |g| group_end(g));
                    if let Some(c) = new_group.child_mut("cTn").and_then(|c| c.child_mut("stCondLst")).and_then(|c| c.child_mut("cond")) {
                        c.set_attr("delay", &end.to_string());
                    }
                    put_in_group(&mut new_group, ef);
                    // Wrapped in the group directly: `put_in_group` expects a click.
                    groups.children.push(Child::E(new_group));
                }
            }
        }
    }
    Ok(())
}

/// Highest `cTn` id inside an element.
fn click_max(e: &Elem) -> u32 {
    let mut m = 0;
    e.walk(&mut |x| {
        if x.is("cTn") {
            m = m.max(x.attr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0));
        }
    });
    m
}

pub(crate) fn main_list(root: &mut Elem) -> Option<&mut Elem> {
    let id = primary(root)?.child("cTn")?.child("childTnLst")?.id;
    let c = root.path(id)?;
    root.at_path_mut(&c)
}
pub(crate) fn para_children(l: &Elem) -> impl Iterator<Item = &Elem> {
    l.elems().filter(|e| e.is("par"))
}
pub(crate) fn children_of(para: &Elem) -> Option<&Elem> {
    para.child("cTn")?.child("childTnLst")
}
pub(crate) fn children_of_mut(para: &mut Elem) -> Option<&mut Elem> {
    para.child_mut("cTn")?.child_mut("childTnLst")
}
pub(crate) fn nth_para_mut(l: &mut Elem, k: usize) -> Option<&mut Elem> {
    l.elems_mut().filter(|e| e.is("par")).nth(k)
}
/// Takes out the `k`-th `para` of a list.
pub(crate) fn remove_par(l: &mut Elem, k: usize) -> Option<Elem> {
    let pos = l.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("par"))).nth(k)?.0;
    match l.children.remove(pos) {
        Child::E(e) => Some(e),
        _ => None,
    }
}
/// Puts a `para` so that it becomes the `k`-th of the list (or the last).
pub(crate) fn insert_par(l: &mut Elem, k: usize, e: Elem) {
    let pos = l.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("par"))).nth(k).map_or(l.children.len(), |x| x.0);
    l.children.insert(pos, Child::E(e));
}
/// Puts an effect into the innermost empty list of a new click or group.
pub(crate) fn put_in_group(new: &mut Elem, ef: Elem) {
    let mut ef = Some(ef);
    new.walk_mut(&mut |e| {
        if ef.is_some() && e.is("childTnLst") && e.elems().next().is_none() {
            e.children.extend(ef.take().map(Child::E));
        }
    });
}
/// When a group of effects ends, in milliseconds from its click: its delay and its longest
/// behaviour (twice if it goes back).
pub(crate) fn group_end(g: &Elem) -> u32 {
    let num = |e: &Elem, k: &str| e.attr(k).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let delay = g.child("cTn").and_then(|c| c.child("stCondLst")).and_then(|c| c.child("cond")).map_or(0, |c| num(c, "delay"));
    let mut end = 0u32;
    g.walk(&mut |e| {
        if e.is("cTn") {
            let d = num(e, "dur").min(600_000) * if e.attr("autoRev").as_deref() == Some("1") { 2 } else { 1 };
            let r = e.child("stCondLst").and_then(|c| c.child("cond")).map_or(0, |c| num(c, "delay")).min(600_000);
            end = end.max(d + r);
        }
    });
    delay.saturating_add(end)
}

/// Removes every effect of these shapes (`ids` are tree ids).
pub(crate) fn remove(a: &mut Tree, shape_ids: &[u32]) {
    let Some(t) = a.root.child("cSld").and_then(|c| c.child("spTree")) else { return };
    let q = ids_of(t, shape_ids);
    prune(&mut a.root, &q);
}

/// `cNvPr` ids of some shapes, including what they contain.
pub(crate) fn ids_of(t: &Elem, shapes: &[u32]) -> BTreeSet<String> {
    let mut s = BTreeSet::new();
    for f in t.elems().filter(|f| shapes.contains(&f.id)) {
        f.walk(&mut |e| {
            if e.is("cNvPr") {
                s.extend(e.attr("id"));
            }
        });
    }
    s
}

/// Removes effects and build entries of shapes that are gone, and whatever is left empty.
pub(crate) fn prune(root: &mut Elem, removed: &BTreeSet<String>) {
    remove_class(root, removed, None);
}

/// Removes the effects of some shapes (`cNvPr` ids), only those of a preset class if given.
fn remove_class(root: &mut Elem, removed: &BTreeSet<String>, class: Option<&str>) {
    if removed.is_empty() {
        return;
    }
    let Some(t) = root.child_mut("timing") else { return };
    if spids(t).iter().all(|s| !removed.contains(s)) {
        return;
    }
    prune_empty(t, removed, class, 0);
    // Sequences started by a click on a shape that is gone go with it.
    if class.is_none() {
        let gone: Vec<u32> = {
            let mut v = vec![];
            t.walk(&mut |e| {
                if e.is("seq") && trigger_of(e).is_some_and(|s| removed.contains(&s)) {
                    v.push(e.id);
                }
            });
            v
        };
        for id in gone {
            if let Some(path) = t.path(id) {
                if let Some((last, up)) = path.split_last() {
                    if let Some(parent) = t.at_path_mut(up) {
                        parent.children.remove(*last);
                    }
                }
            }
        }
        if t.child("tnLst").and_then(|l| l.child("par")).and_then(children_of).is_some_and(|l| l.elems().next().is_none()) {
            t.remove("tnLst");
        }
    }
    // Build entries go with the last effect of their shape.
    let remaining: BTreeSet<String> = t.child("tnLst").map(spids).unwrap_or_default().into_iter().collect();
    let outside: BTreeSet<String> = removed.iter().filter(|s| !remaining.contains(*s)).cloned().collect();
    if let Some(l) = t.child_mut("bldLst") {
        l.children.retain(|h| !matches!(h, Child::E(b) if b.attr("spid").is_some_and(|s| outside.contains(&s))));
        if l.elems().next().is_none() {
            t.remove("bldLst");
        }
    }
    let empty = t.child("tnLst").is_none_or(|l| l.elems().next().is_none());
    if empty {
        root.children.retain(|h| !matches!(h, Child::E(e) if e.is("timing")));
    }
}

/// Returns whether `e` must be removed.
fn prune_empty(e: &mut Elem, q: &BTreeSet<String>, class: Option<&str>, level: usize) -> bool {
    if level > 64 {
        return false;
    }
    let is_class = |c: &Elem| c.attr("presetClass").is_some_and(|k| class.is_none_or(|x| x == k));
    if e.is("par") && e.child("cTn").is_some_and(is_class) && spids(e).iter().any(|s| q.contains(s)) {
        return true;
    }
    if e.is("bldLst") {
        return false;
    }
    let had: Vec<String> = e.elems().map(|h| h.local().to_string()).collect();
    e.children.retain_mut(|h| match h {
        Child::E(x) => !prune_empty(x, q, class, level + 1),
        _ => true,
    });
    let lost = |n: &str, e: &Elem| had.iter().any(|t| t == n) && e.child(n).is_none();
    match e.local() {
        "childTnLst" | "tnLst" => e.elems().next().is_none(),
        "cTn" => lost("childTnLst", e),
        "par" | "seq" | "excl" => lost("cTn", e),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::tree::Tree;

    const SLIDE: &str = r#"<p:sld xmlns:p="p"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="b"/></p:nvSpPr></p:sp></p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3"><p:childTnLst><p:par><p:cTn id="4" presetID="1" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:set><p:cBhvr><p:tgtEl><p:spTgt spid="2"/></p:tgtEl></p:cBhvr></p:set></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par><p:par><p:cTn id="5"><p:childTnLst><p:par><p:cTn id="6" presetID="10" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:animEffect><p:cBhvr><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst><p:bldP spid="2" grpId="0"/><p:bldP spid="3" grpId="0"/></p:bldLst></p:timing></p:sld>"#;

    #[test]
    fn entrances_in_click_order() {
        let a = Tree::read(SLIDE.as_bytes()).unwrap();
        let t = a.root.child("cSld").unwrap().child("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
        let a0 = Animation { id: ids[0], effect: Effect::Appear, output: false, start: Start::Click, phase: 0, ini_ms: 0, dur_ms: 0, para: None };
        assert_eq!(effects(&a.root), vec![vec![a0], vec![Animation { id: ids[1], effect: Effect::Fade, ..a0 }]]);
    }

    #[test]
    fn deleting_removes_its_animation() {
        let mut a = Tree::read(SLIDE.as_bytes()).unwrap();
        prune(&mut a.root, &["3".to_string()].into());
        let s = String::from_utf8(a.write()).unwrap();
        assert!(!s.contains("spid=\"3\"") && s.contains("spid=\"2\"") && !s.contains("cTn id=\"5\""), "{s}");
        assert_eq!(effects(&a.root).len(), 1);
        prune(&mut a.root, &["2".to_string()].into());
        assert!(!String::from_utf8(a.write()).unwrap().contains("timing"));
    }

    #[test]
    fn added_entrances_and_exits_read_back() {
        let mut a = Tree::read(SLIDE.as_bytes()).unwrap();
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("timing")));
        let t = a.root.child("cSld").unwrap().child("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
        add(&mut a, &[ids[0]], Effect::FlyIn(Direction::Down), false).unwrap();
        add(&mut a, &[ids[1]], Effect::Zoom, false).unwrap();
        add(&mut a, &[ids[0]], Effect::Wipe(Direction::Left), true).unwrap();
        let p = effects(&a.root);
        assert_eq!(p.len(), 3, "{p:?}");
        assert_eq!(p[0], vec![Animation { id: ids[0], effect: Effect::FlyIn(Direction::Down), output: false, start: Start::Click, phase: 0, ini_ms: 0, dur_ms: 500, para: None }]);
        assert_eq!(p[1][0].effect, Effect::Zoom);
        assert_eq!(p[2], vec![Animation { id: ids[0], effect: Effect::Wipe(Direction::Left), output: true, start: Start::Click, phase: 0, ini_ms: 0, dur_ms: 500, para: None }]);
        // Visible between its entrance and its exit.
        assert!(!visible(&p, ids[0], 0) && visible(&p, ids[0], 1) && visible(&p, ids[0], 2) && !visible(&p, ids[0], 3));
        // Replacing an entrance keeps the exit; the cTn ids stay unique.
        add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
        let p = effects(&a.root);
        assert_eq!(p.len(), 3);
        assert!(p.iter().flatten().any(|x| x.id == ids[0] && x.output) && p.iter().flatten().any(|x| x.id == ids[0] && !x.output && x.effect == Effect::Fade));
        let x = String::from_utf8(a.write()).unwrap();
        let mut seen = BTreeSet::new();
        for t in x.split("<p:cTn id=\"").skip(1) {
            assert!(seen.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
        }
        assert!(x.find("</p:cSld>").unwrap() < x.find("<p:timing>").unwrap() && x.contains("<p:bldLst>") == false);
        // Removing everything leaves no timing at all.
        remove(&mut a, &ids);
        assert!(!String::from_utf8(a.write()).unwrap().contains("timing"));
    }

    fn without_timing() -> (Tree, Vec<u32>) {
        let mut a = Tree::read(SLIDE.as_bytes()).unwrap();
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("timing")));
        let t = a.root.child("cSld").unwrap().child("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
        (a, ids)
    }
    fn unique_ctn(a: &Tree) {
        let x = String::from_utf8(a.write()).unwrap();
        let mut seen = BTreeSet::new();
        for t in x.split("<p:cTn id=\"").skip(1) {
            assert!(seen.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
        }
    }

    #[test]
    fn emphasis_and_motion_paths() {
        let (mut a, ids) = without_timing();
        add(&mut a, &[ids[0]], Effect::Appear, false).unwrap();
        add(&mut a, &[ids[0]], Effect::Pulse, false).unwrap();
        add(&mut a, &[ids[0]], Effect::Rotate, false).unwrap();
        add(&mut a, &[ids[1]], Effect::MotionPath(250, -100), false).unwrap();
        let p = effects(&a.root);
        let e: Vec<Effect> = p.iter().flatten().map(|x| x.effect).collect();
        assert_eq!(e, [Effect::Appear, Effect::Pulse, Effect::Rotate, Effect::MotionPath(250, -100)]);
        // Emphasis does not hide or show; the path moves the shape from its click on.
        assert!(visible(&p, ids[0], 1) && visible(&p, ids[0], 3));
        assert!(visible(&p, ids[1], 0));
        assert_eq!(offset(&p, ids[1], 3), (0, 0));
        assert_eq!(offset(&p, ids[1], 4), (250, -100));
        let x = String::from_utf8(a.write()).unwrap();
        assert!(x.contains("presetClass=\"emph\"") && x.contains("<p:animRot by=\"21600000\"") && x.contains("path=\"M 0 0 L 0.25 -0.1 E\""), "{x}");
        unique_ctn(&a);
    }

    #[test]
    fn with_previous_and_after_previous() {
        let (mut a, ids) = without_timing();
        add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
        add(&mut a, &[ids[1]], Effect::FlyIn(Direction::Left), false).unwrap();
        assert!(set_start(&mut a, ids[0], Start::WithPrevious).is_err(), "the first has nothing before it");
        set_start(&mut a, ids[1], Start::WithPrevious).unwrap();
        let p = effects(&a.root);
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!((p[0][1].id, p[0][1].start, p[0][1].phase), (ids[1], Start::WithPrevious, 0));
        set_start(&mut a, ids[1], Start::AfterPrevious).unwrap();
        let p = effects(&a.root);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0][1].start, p[0][1].phase, p[0][1].ini_ms, p[0][1].dur_ms), (Start::AfterPrevious, 1, 500, 500));
        let x = String::from_utf8(a.write()).unwrap();
        assert!(x.contains("<p:cond delay=\"500\"/>") && x.contains("nodeType=\"afterEffect\""), "starts when the fade ends: {x}");
        // Back to its own click.
        set_start(&mut a, ids[1], Start::Click).unwrap();
        let p = effects(&a.root);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1][0].start, Start::Click);
        unique_ctn(&a);
        // Removing the shape that was alone in its click leaves no empty click.
        remove(&mut a, &[ids[1]]);
        assert_eq!(effects(&a.root).len(), 1);
    }

    #[test]
    fn many_repeated_targets_are_quick() {
        // 200 000 targets in one effect (repeated and different) used to make the show wait.
        let mut x = String::from("<p:par xmlns:p=\"p\">");
        for k in 0..200_000 {
            x += &format!("<p:spTgt spid=\"{}\"/>", k % 30_000);
        }
        x += "</p:par>";
        let e = Tree::read(x.as_bytes()).unwrap();
        let t = std::time::Instant::now();
        let v = targets_of(&e.root);
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(v.len(), MAX_TARGETS);
        assert_eq!(v[0].0, "0");
    }
}
