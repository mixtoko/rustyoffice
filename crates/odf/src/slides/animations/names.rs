//! The names both formats give to the same things: presets and their options, attributes, wipes
//! and the expressions of a behaviour.

/// PowerPoint's preset number, and LibreOffice's name for the entrance and for the exit.
const IN_OUTS: &[(u32, &str, &str)] = &[
    (1, "appear", "disappear"),
    (2, "fly-in", "fly-out"),
    (3, "venetian-blinds", "venetian-blinds"),
    (4, "box", "box"),
    (5, "checkerboard", "checkerboard"),
    (6, "circle", "circle"),
    (7, "fly-in-slow", "crawl-out"),
    (8, "diamond", "diamond"),
    (9, "dissolve-in", "dissolve"),
    (10, "fade-in", "fade-out"),
    (11, "flash-once", "flash-once"),
    (12, "peek-in", "peek-out"),
    (13, "plus", "plus"),
    (14, "random-bars", "random-bars"),
    (15, "spiral-in", "spiral-out"),
    (16, "split", "split"),
    (17, "stretchy", "collapse"),
    (18, "diagonal-squares", "diagonal-squares"),
    (19, "swivel", "swivel"),
    (20, "wedge", "wedge"),
    (21, "wheel", "wheel"),
    (22, "wipe", "wipe"),
    (23, "zoom", "zoom"),
    (24, "random", "random"),
    (25, "boomerang", "boomerang"),
    (26, "bounce", "bounce"),
    (27, "colored-lettering", "colored-lettering"),
    (28, "movie-credits", "movie-credits"),
    (29, "ease-in", "ease-out"),
    (30, "float", "float"),
    (31, "turn-and-grow", "turn-and-grow"),
    (34, "breaks", "breaks"),
    (35, "pinwheel", "pinwheel"),
    (37, "rise-up", "sink-down"),
    (38, "falling-in", "swish"),
    (39, "thread", "thread"),
    (40, "unfold", "unfold"),
    (41, "whip", "whip"),
    (42, "ascend", "descend"),
    (43, "center-revolve", "center-revolve"),
    (45, "fade-in-and-swivel", "fade-out-and-swivel"),
    (47, "descend", "ascend"),
    (48, "sling", "sling"),
    (49, "spin-in", "spin-out"),
    (50, "compress", "stretchy"),
    (51, "magnify", "magnify"),
    (52, "curve-up", "curve-down"),
    (53, "fade-in-and-zoom", "fade-out-and-zoom"),
    (54, "glide", "glide"),
    (55, "expand", "contract"),
    (56, "flip", "flip"),
    (58, "fold", "fold"),
];
const EMPHASES: &[(u32, &str)] = &[
    (1, "fill-color"),
    (2, "font"),
    (3, "font-color"),
    (4, "font-size"),
    (5, "font-style"),
    (6, "grow-and-shrink"),
    (7, "line-color"),
    (8, "spin"),
    (9, "transparency"),
    (10, "bold-flash"),
    (14, "blast"),
    (15, "bold-reveal"),
    (16, "color-over-by-word"),
    (18, "reveal-underline"),
    (19, "color-blend"),
    (20, "color-over-by-letter"),
    (21, "complementary-color"),
    (22, "complementary-color-2"),
    (23, "contrasting-color"),
    (24, "darken"),
    (25, "desaturate"),
    (26, "flash-bulb"),
    (27, "flicker"),
    (28, "grow-with-color"),
    (30, "lighten"),
    (31, "style-emphasis"),
    (32, "teeter"),
    (33, "vertical-highlight"),
    (34, "wave"),
    (35, "blink"),
    (36, "shimmer"),
];
/// Motion paths, by number less one.
const PATHS: [&str; 64] = [
    "circle", "right-triangle", "diamond", "hexagon", "5-point-star", "crescent-moon", "square", "trapezoid", "heart", "octagon", "6-point-star", "oval", "equal-triangle", "parallelogram", "pentagon", "4-point-star", "8-point-star", "teardrop", "pointy-star", "curved-square", "curved-x", "vertical-figure-8", "curvy-star",
    "loop-de-loop", "buzz-saw", "horizontal-figure-8", "peanut", "figure-8-four", "neutron", "swoosh", "bean", "clover", "inverted-triangle", "inverted-square", "left", "turn-down-right", "arc-down", "zigzag", "s-curve-2", "sine-wave", "bounce-left", "down", "turn-up", "arc-up", "heartbeat", "spiral-right", "wave", "curvy-left",
    "diagonal-down-right", "turn-down", "arc-left", "funnel", "spring", "bounce-right", "spiral-left", "diagonal-up-right", "turn-up-right", "arc-right", "s-curve-1", "decaying-wave", "curvy-right", "stairs-down", "right", "up",
];

/// What an effect is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Class {
    #[default]
    Entrance,
    Exit,
    Emphasis,
    Path,
    /// An order to a video or a sound.
    Media,
}
/// Orders to a clip: PowerPoint's preset number and command, LibreOffice's command and preset.
const CALLS: [(u32, &str, &str, &str); 3] = [(1, "playFrom(0.0)", "play", "start"), (2, "togglePause", "toggle-pause", "toggle-pause"), (3, "stop", "stop", "stop")];
/// LibreOffice's name of a command of PowerPoint.
pub fn call(cmd: &str) -> Option<&'static str> {
    Some(match cmd.split('(').next()?.trim() {
        "play" | "playFrom" | "resume" => "play",
        "togglePause" => "toggle-pause",
        "pause" | "stop" => "stop",
        _ => return None,
    })
}
/// The command as this program knows it, and PowerPoint's preset number and command.
pub fn pptx_call(name: &str) -> Option<(&'static str, u32, &'static str)> {
    CALLS.iter().find(|c| c.2 == name).map(|c| (c.2, c.0, c.1))
}
impl Class {
    pub fn pptx(self) -> &'static str {
        ["entr", "exit", "emph", "path", "mediacall"][self as usize]
    }
    pub fn odp(self) -> &'static str {
        ["entrance", "exit", "emphasis", "motion-path", "media-call"][self as usize]
    }
    pub fn of(s: &str) -> Option<Class> {
        Some(match s {
            "entr" | "entrance" => Class::Entrance,
            "exit" => Class::Exit,
            "emph" | "emphasis" => Class::Emphasis,
            "path" | "motion-path" => Class::Path,
            "mediacall" | "media-call" => Class::Media,
            _ => return None,
        })
    }
}

/// LibreOffice's name of a preset; empty if it has none.
pub fn preset(c: Class, id: u32) -> String {
    match c {
        Class::Entrance => IN_OUTS.iter().find(|p| p.0 == id).map(|p| format!("ooo-entrance-{}", p.1)),
        Class::Exit => IN_OUTS.iter().find(|p| p.0 == id).map(|p| format!("ooo-exit-{}", p.2)),
        Class::Emphasis => EMPHASES.iter().find(|p| p.0 == id).map(|p| format!("ooo-emphasis-{}", p.1)),
        Class::Path => PATHS.get((id as usize).wrapping_sub(1)).map(|p| format!("ooo-motionpath-{p}")),
        Class::Media => CALLS.iter().find(|c| c.0 == id).map(|c| format!("ooo-media-{}", c.3)),
    }
    .unwrap_or_default()
}
/// PowerPoint's number of a preset of LibreOffice; 0 if it has none.
pub fn preset_id(c: Class, name: &str) -> u32 {
    let n = |pre: &str| name.strip_prefix(pre).unwrap_or(name).to_string();
    match c {
        Class::Entrance => IN_OUTS.iter().find(|p| p.1 == n("ooo-entrance-")).map(|p| p.0),
        Class::Exit => IN_OUTS.iter().find(|p| p.2 == n("ooo-exit-")).map(|p| p.0),
        Class::Emphasis => EMPHASES.iter().find(|p| p.1 == n("ooo-emphasis-")).map(|p| p.0),
        Class::Path => PATHS.iter().position(|p| *p == n("ooo-motionpath-")).map(|p| p as u32 + 1),
        Class::Media => CALLS.iter().find(|p| p.3 == n("ooo-media-")).map(|p| p.0),
    }
    .unwrap_or(0)
}

const SIDES: &[(u32, &str)] = &[(1, "from-top"), (2, "from-right"), (4, "from-bottom"), (8, "from-left"), (12, "from-bottom-left"), (6, "from-bottom-right"), (9, "from-top-left"), (3, "from-top-right")];
const ACROSS: &[(u32, &str)] = &[(10, "vertical"), (5, "horizontal")];
const CHECKERS: &[(u32, &str)] = &[(10, "across"), (5, "downward")];
const STRETCH: &[(u32, &str)] = &[(10, "across"), (5, "downward"), (1, "from-top"), (2, "from-right"), (4, "from-bottom"), (8, "from-left"), (12, "from-bottom-left"), (6, "from-bottom-right"), (9, "from-top-left"), (3, "from-top-right")];
const IN_OUT: &[(u32, &str)] = &[(16, "in"), (32, "out")];
const SPLITS: &[(u32, &str)] = &[(26, "horizontal-in"), (42, "horizontal-out"), (21, "vertical-in"), (37, "vertical-out")];
const DIAGONALS: &[(u32, &str)] = &[(12, "left-to-bottom"), (9, "left-to-top"), (6, "right-to-bottom"), (3, "right-to-top")];
const ZOOMS: &[(u32, &str)] = &[(16, "in"), (272, "in-slightly"), (528, "in-from-screen-center"), (32, "out"), (288, "out-slightly"), (36, "out-from-screen-center"), (544, "out-to-screen-center")];

fn options(c: Class, id: u32) -> &'static [(u32, &'static str)] {
    if !matches!(c, Class::Entrance | Class::Exit) {
        return &[];
    }
    match id {
        2 | 7 | 12 | 22 => SIDES,
        3 | 14 | 19 => ACROSS,
        5 => CHECKERS,
        4 | 6 | 8 | 13 => IN_OUT,
        16 => SPLITS,
        17 => STRETCH,
        18 => DIAGONALS,
        23 | 53 => ZOOMS,
        _ => &[],
    }
}
/// LibreOffice's name of a preset's option. The ones without a name keep their number.
pub fn option(c: Class, id: u32, sub: u32) -> Option<String> {
    let known = options(c, id).iter().find(|o| o.0 == sub).map(|o| match o.1.strip_prefix("from-") {
        // Flying and crawling out are to a side.
        Some(side) if c == Class::Exit && matches!(id, 2 | 7) => format!("to-{side}"),
        _ => o.1.to_string(),
    });
    known.or_else(|| (sub != 0).then(|| sub.to_string()))
}
pub fn option_id(c: Class, id: u32, name: &str) -> u32 {
    // An exit goes to a side; its number is the one of coming from there.
    let n = name.strip_prefix("to-").map_or(name.to_string(), |n| format!("from-{n}"));
    options(c, id).iter().find(|o| o.1 == name || o.1 == n).map(|o| o.0).or_else(|| name.parse().ok()).unwrap_or(0)
}

/// Attributes that change: PowerPoint's name and LibreOffice's, which is the one used here.
const ATTRS: &[(&str, &str)] = &[
    ("style.visibility", "visibility"),
    ("ppt_x", "x"),
    ("ppt_y", "y"),
    ("ppt_w", "width"),
    ("ppt_h", "height"),
    ("style.rotation", "rotate"),
    ("r", "rotate"),
    ("ppt_r", "rotate"),
    ("xshear", "skewX"),
    ("style.opacity", "opacity"),
    ("fillcolor", "fill-color"),
    ("fill.color", "fill-color"),
    ("fill.type", "fill"),
    ("stroke.color", "stroke-color"),
    ("strokecolor", "stroke-color"),
    ("stroke.on", "stroke"),
    ("style.color", "color"),
    ("style.fontWeight", "font-weight"),
    ("style.fontStyle", "font-style"),
    ("style.fontSize", "font-size"),
    ("style.fontFamily", "font-family"),
    ("style.textDecorationUnderline", "text-underline"),
];
pub fn attr(pptx: &str) -> Option<&'static str> {
    ATTRS.iter().find(|a| a.0 == pptx).map(|a| a.1)
}
pub fn pptx_attr(odp: &str) -> Option<(&'static str, &'static str)> {
    ATTRS.iter().find(|a| a.1 == odp).copied()
}
/// Attributes PowerPoint sets next to others that say it all.
pub fn needless(pptx: &str) -> bool {
    matches!(pptx, "fill.on" | "stroke.type")
}

/// A mask: PowerPoint's filter, and LibreOffice's type, subtype and whether it is reversed.
const WIPES: &[(&str, &str, &str, bool)] = &[
    ("fade", "fade", "crossfade", false),
    ("dissolve", "dissolve", "", false),
    ("wipe(left)", "barWipe", "leftToRight", false),
    ("wipe(right)", "barWipe", "leftToRight", true),
    ("wipe(up)", "barWipe", "topToBottom", false),
    ("wipe(down)", "barWipe", "topToBottom", true),
    ("slide(fromLeft)", "slideWipe", "fromLeft", false),
    ("slide(fromRight)", "slideWipe", "fromRight", false),
    ("slide(fromTop)", "slideWipe", "fromTop", false),
    ("slide(fromBottom)", "slideWipe", "fromBottom", false),
    ("blinds(horizontal)", "blindsWipe", "horizontal", false),
    ("blinds(vertical)", "blindsWipe", "vertical", false),
    ("box(out)", "irisWipe", "rectangle", false),
    ("box(in)", "irisWipe", "rectangle", true),
    ("diamond(out)", "irisWipe", "diamond", false),
    ("diamond(in)", "irisWipe", "diamond", true),
    ("checkerboard(across)", "checkerBoardWipe", "across", false),
    ("checkerboard(down)", "checkerBoardWipe", "down", false),
    ("circle(out)", "ellipseWipe", "horizontal", false),
    ("circle(in)", "ellipseWipe", "horizontal", true),
    ("plus(in)", "fourBoxWipe", "cornersIn", false),
    ("plus(out)", "fourBoxWipe", "cornersIn", true),
    ("randombar(horizontal)", "randomBarWipe", "horizontal", false),
    ("randombar(vertical)", "randomBarWipe", "vertical", false),
    ("barn(outHorizontal)", "barnDoorWipe", "horizontal", false),
    ("barn(inHorizontal)", "barnDoorWipe", "horizontal", true),
    ("barn(outVertical)", "barnDoorWipe", "vertical", false),
    ("barn(inVertical)", "barnDoorWipe", "vertical", true),
    ("strips(downRight)", "waterfallWipe", "horizontalLeft", false),
    ("strips(upLeft)", "waterfallWipe", "horizontalLeft", true),
    ("strips(downLeft)", "waterfallWipe", "horizontalRight", false),
    ("strips(upRight)", "waterfallWipe", "horizontalRight", true),
    ("wedge", "fanWipe", "centerTop", false),
    ("wheel(1)", "pinWheelWipe", "oneBlade", false),
    ("wheel(2)", "pinWheelWipe", "twoBladeVertical", false),
    ("wheel(3)", "pinWheelWipe", "threeBlade", false),
    ("wheel(4)", "pinWheelWipe", "fourBlade", false),
    ("wheel(8)", "pinWheelWipe", "eightBlade", false),
];
/// Type, subtype and direction of a filter of PowerPoint; the first one it names that is known.
pub fn wipe(filter: &str) -> Option<(&'static str, &'static str, bool)> {
    filter.split(';').find_map(|f| WIPES.iter().find(|w| w.0 == f.trim())).map(|w| (w.1, w.2, w.3))
}
pub fn filter(kind: &str, sub: &str, reverse: bool) -> Option<&'static str> {
    let of = || WIPES.iter().filter(|w| w.1 == kind);
    let same = of().filter(|w| w.2 == sub || w.2.is_empty() || kind == "ellipseWipe");
    same.clone().find(|w| w.3 == reverse).or_else(|| same.clone().next()).or_else(|| if sub.is_empty() { of().next() } else { None }).map(|w| w.0)
}

/// What PowerPoint has nearest to a wipe of LibreOffice that it does not have: the wipe, and its preset and option.
pub fn nearest(kind: &str, sub: &str, reverse: bool) -> Option<((&'static str, &'static str, bool), u32, u32)> {
    Some(match kind {
        // One blade goes around as the hand of a clock does.
        "clockWipe" => (("pinWheelWipe", "oneBlade", false), 21, 1),
        "snakeWipe" if sub.ends_with("Vertical") => (("barWipe", "leftToRight", reverse), 22, if reverse { 2 } else { 8 }),
        "snakeWipe" => (("barWipe", "topToBottom", reverse), 22, if reverse { 4 } else { 1 }),
        // From the edges to the middle.
        "spiralWipe" => (("irisWipe", "rectangle", !reverse), 4, if reverse { 32 } else { 16 }),
        _ => return None,
    })
}

/// Longest expression or list of values kept.
const LONGEST: usize = 20_000;
/// An expression of PowerPoint (`1+#ppt_w/2`) as LibreOffice writes it (`1+width/2`).
pub fn expression(s: &str) -> String {
    let mut s: String = s.chars().take(LONGEST).collect();
    for (a, b) in [("ppt_x", "x"), ("ppt_y", "y"), ("ppt_w", "width"), ("ppt_h", "height")] {
        s = s.replace(&format!("#{a}"), b).replace(a, b);
    }
    s
}
pub fn pptx_expression(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 16);
    let mut word = String::new();
    let end = |o: &mut String, w: &mut String| {
        o.push_str(match w.as_str() {
            "x" => "#ppt_x",
            "y" => "#ppt_y",
            "width" => "#ppt_w",
            "height" => "#ppt_h",
            w => w,
        });
        w.clear();
    };
    for c in s.chars().take(LONGEST) {
        if c.is_alphanumeric() || c == '_' || c == '#' {
            word.push(c);
        } else {
            end(&mut o, &mut word);
            o.push(c);
        }
    }
    end(&mut o, &mut word);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_both_ways() {
        for c in [Class::Entrance, Class::Exit, Class::Emphasis, Class::Path] {
            for id in 1..65 {
                let n = preset(c, id);
                assert!(n.is_empty() || preset_id(c, &n) == id, "{c:?} {id} {n}");
                for sub in [1, 2, 3, 4, 5, 6, 8, 9, 10, 12, 16, 21, 26, 32, 36, 37, 42, 272, 288, 528, 544, 77] {
                    assert_eq!(option_id(c, id, &option(c, id, sub).unwrap()), sub);
                }
            }
        }
        assert_eq!(option_id(Class::Exit, 2, "to-left"), 8);
        assert_eq!(option(Class::Exit, 2, 8).as_deref(), Some("to-left"));
        assert_eq!(option(Class::Exit, 12, 8).as_deref(), Some("from-left"));
        assert_eq!(option(Class::Entrance, 17, 12).as_deref(), Some("from-bottom-left"));
        for w in WIPES {
            let (k, s, r) = wipe(w.0).unwrap();
            assert_eq!(filter(k, s, r), Some(w.0));
        }
        assert_eq!(filter("ellipseWipe", "vertical", true), Some("circle(in)"));
        assert_eq!(filter("snakeWipe", "x", false), None);
    }
    #[test]
    fn expressions_go_both_ways() {
        for (a, b) in [("1+#ppt_h/2", "1+height/2"), ("#ppt_y-sin(pi*$)/3", "y-sin(pi*$)/3"), ("(#ppt_w*0.10)", "(width*0.10)"), ("0.5", "0.5"), ("max(#ppt_x,1)", "max(x,1)")] {
            assert_eq!(expression(a), b);
            assert_eq!(pptx_expression(b), a);
        }
        assert_eq!(pptx_expression("#ff00aa"), "#ff00aa");
    }
}
