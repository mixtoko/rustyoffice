//! An effect over time: its behaviours (`p:set`, `p:anim`, `p:animEffect`, `p:animScale`,
//! `p:animRot`, `p:animMotion`, `p:animClr`) as the state of the shape at a moment. The slide show
//! plays any effect made of these, also those the editor does not offer.
use ooxml::light_sort::LightSort as _;
use super::filter::Filter;
use super::formula::{Formula, Vars};
use super::options::{fraction, iterate_of, repeat_of, yes, Repeat, TextBy};
use super::path::Path;
use ooxml::tree::Elem;

/// Most behaviours of one effect and most values of one of them.
const MAX: usize = 200;

/// A shape at a moment. Place and size in fractions of the slide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub visible: bool,
    /// Its centre.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Degrees, clockwise.
    pub rot: f32,
    pub opacity: f32,
    /// Mask, how much has gone by, and whether it is going away.
    pub mask: Option<(Filter, f32, bool)>,
    /// How much of the effect's colours it has (0 to 1).
    pub tint: f32,
}
impl State {
    /// At rest in a box (corner and size) of a slide of `pw` by `ph`.
    pub fn at(b: [f32; 4], pw: f32, ph: f32) -> State {
        let (pw, ph) = (pw.max(1.), ph.max(1.));
        State { visible: true, x: (b[0] + b[2] / 2.) / pw, y: (b[1] + b[3] / 2.) / ph, w: (b[2] / pw).max(1e-4), h: (b[3] / ph).max(1e-4), rot: 0., opacity: 1., mask: None, tint: 0. }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Fill,
    Line,
    Text,
    /// What is most of the shape: its fill, or its text without one, or its line.
    Most,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recolor {
    To(u32),
    /// Added to hue (turns), saturation and lightness (-1 to 1).
    Hsl(f32, f32, f32),
    /// Of the letters, not of their colour.
    Bold,
    Underlined,
}
impl Recolor {
    pub fn apply(self, c: u32) -> u32 {
        match self {
            Recolor::To(n) => n,
            Recolor::Bold | Recolor::Underlined => c,
            Recolor::Hsl(h, s, l) => {
                let v = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|x| x as f32 / 255.);
                let (mx, mn) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
                let (l0, d) = ((mx + mn) / 2., mx - mn);
                let s0 = if d == 0. { 0. } else { d / (1. - (2. * l0 - 1.).abs()).max(1e-4) };
                let h0 = if d == 0. {
                    0.
                } else if mx == v[0] {
                    ((v[1] - v[2]) / d).rem_euclid(6.) / 6.
                } else if mx == v[1] {
                    ((v[2] - v[0]) / d + 2.) / 6.
                } else {
                    ((v[0] - v[1]) / d + 4.) / 6.
                };
                let (h, s, l) = ((h0 + h).rem_euclid(1.), (s0 + s).clamp(0., 1.), (l0 + l).clamp(0., 1.));
                let c = (1. - (2. * l - 1.).abs()) * s;
                let x = c * (1. - ((h * 6.) % 2. - 1.).abs());
                let (r, g, b) = match (h * 6.) as u32 {
                    0 => (c, x, 0.),
                    1 => (x, c, 0.),
                    2 => (0., c, x),
                    3 => (0., x, c),
                    4 => (x, 0., c),
                    _ => (c, 0., x),
                };
                [r, g, b].iter().fold(0, |a, v| a << 8 | (((v + l - c / 2.) * 255.).round().clamp(0., 255.) as u32))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Attr {
    X,
    Y,
    W,
    H,
    Rot,
    Opacity,
    Visible,
    /// It has its other look: 1 or 0.
    Letters,
}
#[derive(Clone, Debug, PartialEq)]
enum What {
    /// Values at times (0 to 1), each through its formula; `true`: they jump.
    Keys(Attr, Vec<(f32, Formula, Option<Formula>)>, bool),
    /// Added at the end.
    By(Attr, Formula),
    Mask(Filter, bool),
    Scale { from: Option<(f32, f32)>, to: Option<(f32, f32)>, by: Option<(f32, f32)> },
    Turn { from: Option<f32>, to: Option<f32>, by: Option<f32> },
    Move(Path),
    Tint,
}
#[derive(Clone, Debug, PartialEq)]
struct Behaviour {
    begin: f32,
    /// None: until the effect ends and after it.
    dur: Option<f32>,
    accel: f32,
    decel: f32,
    auto_rev: bool,
    repeat: f32,
    hold: bool,
    /// `tmFilter`: how far it is at each time.
    curve: Vec<(f32, f32)>,
    what: What,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    parts: Vec<Behaviour>,
    /// Colours the shape ends with.
    pub tints: Vec<(Part, Recolor)>,
    /// One time through, in milliseconds.
    pub cycle: f32,
    pub repeat: Repeat,
    accel: f32,
    decel: f32,
    auto_rev: bool,
    rewind: bool,
    /// Words or letters, and the wait between them.
    pub text: Option<(TextBy, f32)>,
    entrance: bool,
    exit: bool,
    /// Relationship of the sound it plays.
    pub sound: Option<String>,
    /// What becomes of the shape after it: with the next click or as soon as it ends (`true`,
    /// `false`), and in which colour (`None`: hidden).
    pub after: Option<(bool, Option<u32>)>,
}

/// SMIL's progress with smooth ends.
fn ease(k: f32, a: f32, d: f32) -> f32 {
    let (a, d) = if a + d > 1. { (a / (a + d), d / (a + d)) } else { (a, d) };
    let r = 1. / (1. - a / 2. - d / 2.);
    if a > 0. && k < a {
        r * k * k / (2. * a)
    } else if k <= 1. - d || d <= 0. {
        r * (k - a / 2.)
    } else {
        let t = k - (1. - d);
        r * (1. - d - a / 2. + t * (2. - t / d) / 2.)
    }
}

fn num(e: &Elem, k: &str) -> Option<f32> {
    e.attr(k).and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).filter(|v| v.is_finite())
}
fn value(e: &Elem) -> Option<String> {
    let v = e.elems().next()?;
    v.attr("val")
}
fn formula(s: &str) -> Option<Formula> {
    match s.trim() {
        "visible" | "true" => Some(Formula::number(1.)),
        "hidden" | "false" | "normal" | "none" => Some(Formula::number(0.)),
        "bold" => Some(Formula::number(1.)),
        s => Formula::parse(s),
    }
}

impl Timeline {
    /// Reads an effect (its `par`); `color` resolves the colour inside an element.
    pub fn read(ef: &Elem, color: &dyn Fn(&Elem) -> Option<u32>) -> Timeline {
        let mut t = Timeline { parts: vec![], tints: vec![], cycle: 0., repeat: Repeat::Once, accel: 0., decel: 0., auto_rev: false, rewind: false, text: None, entrance: false, exit: false, sound: None, after: None };
        let Some(c) = ef.child("cTn") else { return t };
        t.repeat = repeat_of(c);
        (t.accel, t.decel) = (fraction(c, "accel"), fraction(c, "decel"));
        (t.auto_rev, t.rewind) = (yes(c, "autoRev"), c.attr("fill").as_deref() == Some("remove"));
        t.cycle = crate::animation::duration(ef) as f32;
        t.text = iterate_of(c, t.cycle as u32);
        (t.entrance, t.exit) = (c.attr("presetClass").as_deref() == Some("entr"), c.attr("presetClass").as_deref() == Some("exit"));
        if let Some(l) = c.child("childTnLst") {
            for b in l.elems().take(MAX) {
                t.behaviour(b, color);
            }
        }
        t.parts.light_sort_by(|a, b| a.begin.total_cmp(&b.begin));
        t.sound = c.child("subTnLst").and_then(sound_of);
        t.after = super::options::after_of(c).map(|(a, e)| (a.next, a.dim.map(|c| e.child("to").and_then(color).unwrap_or(c & 0xFF_FFFF))));
        if let Some((false, Some(c))) = t.after {
            t.tints.push((Part::Most, Recolor::To(c)));
        }
        t
    }
    fn behaviour(&mut self, b: &Elem, color: &dyn Fn(&Elem) -> Option<u32>) {
        let Some(bh) = b.child("cBhvr") else { return };
        let Some(c) = bh.child("cTn") else { return };
        let attrs: Vec<String> = bh.child("attrNameLst").into_iter().flat_map(|l| l.elems()).map(|a| a.text().trim().to_string()).take(4).collect();
        let attr = attrs.first().and_then(|a| {
            Some(match a.as_str() {
                "ppt_x" => Attr::X,
                "ppt_y" => Attr::Y,
                "ppt_w" => Attr::W,
                "ppt_h" => Attr::H,
                "ppt_r" | "r" | "style.rotation" => Attr::Rot,
                "style.opacity" => Attr::Opacity,
                "style.visibility" => Attr::Visible,
                "style.fontWeight" | "style.textDecorationUnderline" => Attr::Letters,
                _ => return None,
            })
        });
        let pair = |n: &str| b.child(n).map(|e| (num(e, "x").unwrap_or(100_000.) / 100_000., num(e, "y").unwrap_or(100_000.) / 100_000.));
        let turn = |k: &str| num(b, k).map(|v| v / 60_000.);
        let mut what = match b.local() {
            "set" => {
                let (Some(a), Some(f)) = (attr, b.child("to").and_then(value).and_then(|v| formula(&v))) else { return };
                What::Keys(a, vec![(0., f, None)], true)
            }
            "anim" => {
                let Some(a) = attr else { return };
                let jumps = b.attr("calcmode").as_deref() == Some("discrete");
                let mut keys: Vec<(f32, Formula, Option<Formula>)> = vec![];
                for k in b.child("tavLst").into_iter().flat_map(|l| l.elems()).filter(|k| k.is("tav")).take(MAX) {
                    let Some(f) = k.child("val").and_then(value).and_then(|v| formula(&v)) else { continue };
                    let fm = k.attr("fmla").filter(|s| !s.is_empty()).and_then(|s| Formula::parse(&s));
                    keys.push((fraction(k, "tm"), f, fm));
                }
                let f = |k: &str| b.attr(k).and_then(|v| formula(&v));
                match (keys.is_empty(), f("to"), f("by")) {
                    (false, ..) => What::Keys(a, keys, jumps),
                    (true, Some(to), _) => {
                        let own = ["#ppt_x", "#ppt_y", "#ppt_w", "#ppt_h", "0", "1", "1", "0"][a as usize];
                        let Some(from) = f("from").or_else(|| Formula::parse(own)) else { return };
                        What::Keys(a, vec![(0., from, None), (1., to, None)], jumps)
                    }
                    (true, None, Some(by)) => What::By(a, by),
                    _ => return,
                }
            }
            "animEffect" => {
                let f = b.attr("filter").unwrap_or_default();
                // `image` with `opacity: 0.5` in its properties is the see-through emphasis.
                if let Some(o) = b.attr("prLst").and_then(|p| p.strip_prefix("opacity:").and_then(|v| v.trim().trim_end_matches(';').parse::<f32>().ok())) {
                    What::Keys(Attr::Opacity, vec![(0., Formula::number(o.clamp(0., 1.)), None)], true)
                } else if f.starts_with("image") {
                    return;
                } else {
                    What::Mask(Filter::parse(&f), b.attr("transition").as_deref() == Some("out"))
                }
            }
            "animScale" => What::Scale { from: pair("from"), to: pair("to"), by: pair("by") },
            "animRot" => What::Turn { from: turn("from"), to: turn("to"), by: turn("by") },
            "animMotion" => match b.attr("path").and_then(|d| Path::parse(&d)) {
                Some(p) => What::Move(p),
                None => return,
            },
            "animClr" => {
                let part = match attrs.first().map(|a| a.as_str()) {
                    Some("fillcolor" | "fill.color" | "ppt_c") => Part::Fill,
                    Some("stroke.color" | "stroke.on") => Part::Line,
                    Some("style.color") => Part::Text,
                    _ => return,
                };
                let to = b.child("to").and_then(color).map(Recolor::To);
                let by = b.child("by").and_then(|x| x.child("hsl")).map(|x| {
                    let v = |k: &str, d: f32| num(x, k).unwrap_or(0.) / d;
                    Recolor::Hsl(v("h", 21_600_000.), v("s", 100_000.), v("l", 100_000.))
                });
                let Some(r) = to.or(by) else { return };
                self.tints.push((part, r));
                What::Tint
            }
            _ => return,
        };
        if let What::Keys(Attr::Letters, keys, jumps) = &mut what {
            // There is nothing between one and the other.
            *jumps = true;
            // A weight may be a number.
            for k in keys {
                let v = k.1.eval(&Vars { x: 0., y: 0., w: 0., h: 0., t: 0. });
                k.1 = Formula::number(if v == 1. || v >= 600. { 1. } else { 0. });
            }
            let new = if attrs[0] == "style.fontWeight" { Recolor::Bold } else { Recolor::Underlined };
            self.tints.push((Part::Text, new));
        }
        let dur = match c.attr("dur").as_deref() {
            Some("indefinite") => None,
            d => Some(d.and_then(|d| d.parse::<f32>().ok()).filter(|d| d.is_finite()).unwrap_or(1.).clamp(1., 600_000.)),
        };
        let begin = c.child("stCondLst").and_then(|l| l.child("cond")).and_then(|x| num(x, "delay")).unwrap_or(0.).clamp(0., 600_000.);
        let repeat = match c.attr("repeatCount").as_deref() {
            Some("indefinite") => 1e6,
            Some(n) => n.parse::<f32>().ok().filter(|n| *n > 0. && n.is_finite()).map_or(1., |n| n / 1000.),
            None => 1.,
        };
        let curve = c.attr("tmFilter").map(|s| s.split(';').take(MAX).filter_map(|p| p.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?)))).collect()).unwrap_or_default();
        // An emphasis or a path keeps what it does unless it says otherwise; a way out ends hidden.
        let hold = match c.attr("fill").as_deref() {
            Some("hold" | "freeze") => true,
            Some("remove") => false,
            _ => matches!(what, What::Scale { .. } | What::Turn { .. }) || b.is("set") && dur.is_none_or(|d| d <= 1.),
        };
        self.parts.push(Behaviour { begin, dur, accel: fraction(c, "accel"), decel: fraction(c, "decel"), auto_rev: yes(c, "autoRev"), repeat, hold, curve, what });
    }

    /// One time through with `n` words or letters.
    fn period(&self, n: usize) -> f32 {
        self.cycle.max(1.) + self.text.map_or(0., |t| t.1 * n.saturating_sub(1) as f32)
    }
    /// How long it plays with `n` words or letters, in milliseconds; `None`: it never ends by itself.
    pub fn length(&self, n: usize) -> Option<f32> {
        let p = self.period(n) * if self.auto_rev { 2. } else { 1. };
        match self.repeat {
            Repeat::Once => Some(p),
            Repeat::Times(k) => Some(p * k as f32 / 1000.),
            _ => None,
        }
    }
    /// It goes on after its click is over, until the slide ends.
    pub fn endless(&self) -> bool {
        self.repeat == Repeat::UntilSlideEnd
    }
    /// Changes the state of the shape (or of its word or letter `item` of `n`) to what this effect
    /// makes of it `t` milliseconds after it began. Infinity is after it has ended.
    pub fn apply(&self, t: f32, item: usize, n: usize, s: &mut State) {
        self.play(t, item, n, s);
        match self.after {
            Some((false, c)) if t >= self.length(n).unwrap_or(f32::INFINITY) => match c {
                Some(_) => s.tint = 1.,
                None => s.visible = false,
            },
            _ => {}
        }
    }
    fn play(&self, t: f32, item: usize, n: usize, s: &mut State) {
        if t < 0. {
            s.visible &= !self.entrance;
            return;
        }
        let period = self.period(n);
        let over = t >= self.length(n).unwrap_or(f32::INFINITY);
        if over && self.rewind {
            // As it was before: not there yet, for an entrance.
            s.visible &= !self.entrance;
            return;
        }
        if self.entrance {
            s.visible = true;
        }
        let once = n <= 1;
        let mut pos = if over {
            // Where the last time through left it.
            if self.auto_rev && !self.entrance && !self.exit { 0. } else { period }
        } else {
            let k = t / period;
            let f = k.fract();
            let f = if self.auto_rev && k as u64 % 2 == 1 { 1. - f } else { f };
            if once { ease(f, self.accel, self.decel) * period } else { f * period }
        };
        if !once {
            let own = pos - item as f32 * self.text.map_or(0., |t| t.1);
            if own < 0. {
                // Still to come: only the first time through it is not there yet.
                s.visible &= !self.entrance;
                return;
            }
            let c = self.cycle.max(1.);
            pos = ease((own / c).min(1.), self.accel, self.decel) * c;
        }
        let back = self.auto_rev && over && !self.entrance && !self.exit;
        self.moment(pos, back, s);
        if self.exit && pos >= self.cycle {
            s.visible = false;
        }
    }

    /// The state at a time of one time through.
    fn moment(&self, t: f32, back: bool, s: &mut State) {
        if back {
            return;
        }
        let v = Vars { x: s.x, y: s.y, w: s.w, h: s.h, t: 0. };
        let (rest, rest_rot) = (*s, s.rot);
        for b in &self.parts {
            if t < b.begin {
                continue;
            }
            let Some(p) = b.progress(t - b.begin) else { continue };
            match &b.what {
                What::Keys(a, keys, jumps) => {
                    let Some(r) = key_value(keys, *jumps, p, &v) else { continue };
                    match a {
                        Attr::X => s.x = r,
                        Attr::Y => s.y = r,
                        Attr::W => s.w = r,
                        Attr::H => s.h = r,
                        Attr::Rot => s.rot = rest_rot + r,
                        Attr::Opacity => s.opacity = rest.opacity * r.clamp(0., 1.),
                        Attr::Visible => s.visible = r >= 0.5,
                        Attr::Letters => s.tint = s.tint.max(r),
                    }
                }
                What::By(a, f) => {
                    let r = f.eval(&v) * p;
                    match a {
                        Attr::X => s.x += r,
                        Attr::Y => s.y += r,
                        Attr::W => s.w += r,
                        Attr::H => s.h += r,
                        Attr::Rot => s.rot += r,
                        Attr::Opacity => s.opacity = (s.opacity + r).clamp(0., 1.),
                        Attr::Visible | Attr::Letters => {}
                    }
                }
                What::Mask(Filter::Fade, out) => s.opacity *= if *out { 1. - p } else { p },
                What::Mask(f, out) => {
                    if *out || p < 1. {
                        s.mask = Some((*f, p, *out));
                    }
                }
                What::Scale { from, to, by } => {
                    let now = (s.w / rest.w.max(1e-6), s.h / rest.h.max(1e-6));
                    let a = from.unwrap_or(now);
                    let z = to.or(by.map(|b| (a.0 * b.0, a.1 * b.1))).unwrap_or(a);
                    s.w = rest.w * (a.0 + (z.0 - a.0) * p);
                    s.h = rest.h * (a.1 + (z.1 - a.1) * p);
                }
                What::Turn { from, to, by } => {
                    let a = from.map_or(s.rot, |f| rest_rot + f);
                    let z = to.map(|t| rest_rot + t).or(by.map(|b| a + b)).unwrap_or(a);
                    s.rot = a + (z - a) * p;
                }
                What::Move(path) => {
                    let d = path.at(p);
                    (s.x, s.y) = (s.x + d.0, s.y + d.1);
                }
                What::Tint => s.tint = s.tint.max(p),
            }
        }
    }
}

impl Behaviour {
    /// How far it is `t` milliseconds after it began, if it does something then.
    fn progress(&self, t: f32) -> Option<f32> {
        let Some(d) = self.dur else { return Some(1.) };
        let e = t / d;
        let total = self.repeat * if self.auto_rev { 2. } else { 1. };
        let p = if e >= total {
            if !self.hold && e > total {
                return None;
            }
            if self.auto_rev { 0. } else { 1. }
        } else {
            let f = e.fract();
            ease(if self.auto_rev && e as u64 % 2 == 1 { 1. - f } else { f }, self.accel, self.decel)
        };
        Some(if self.curve.is_empty() { p } else { between(&self.curve, p) })
    }
}
fn between(c: &[(f32, f32)], p: f32) -> f32 {
    let i = c.partition_point(|x| x.0 <= p);
    let r = match (i.checked_sub(1).and_then(|i| c.get(i)), c.get(i)) {
        (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (p - a.0) / (b.0 - a.0),
        (Some(a), _) => a.1,
        (None, b) => b.map_or(p, |b| b.1),
    };
    if r.is_finite() { r.clamp(0., 1.) } else { p }
}
fn key_value(keys: &[(f32, Formula, Option<Formula>)], jumps: bool, p: f32, v: &Vars) -> Option<f32> {
    let i = keys.partition_point(|k| k.0 <= p).max(1);
    let a = keys.get(i - 1)?;
    let (r, f) = match keys.get(i) {
        Some(b) if !jumps && b.0 > a.0 => {
            let (x, y) = (a.1.eval(v), b.1.eval(v));
            (x + (y - x) * ((p - a.0) / (b.0 - a.0)).clamp(0., 1.), a.2.as_ref())
        }
        _ => (a.1.eval(v), a.2.as_ref()),
    };
    // The formula of the piece takes the value as `$`.
    Some(f.map_or(r, |f| f.eval(&Vars { t: r, ..*v })))
}

/// Relationship id of the sound in an effect's `subTnLst`.
pub(crate) fn sound_of(l: &Elem) -> Option<String> {
    let mut r = None;
    l.walk(&mut |e| {
        if r.is_none() && e.is("sndTgt") {
            r = e.attr("embed");
        }
    });
    r
}
