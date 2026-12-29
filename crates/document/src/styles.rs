//! Word styles: inheritance and application of properties.
use ooxml::light_sort::LightSort as _;
use crate::*;
use ooxml::theme::{hex, Theme};
pub(crate) use ooxml::theme::picked::vary;
use ooxml::xml::Node;
use std::collections::HashMap;

pub struct Styles {
    pub theme: Theme,
    nodes: HashMap<String, Node>,
    def_r: Option<Node>,
    def_p: Option<Node>,
    pub default_para: Option<String>,
    pub default_table: Option<String>,
    cache: HashMap<String, (PropP, PropC)>,
}

pub fn twips(n: &Node, k: &str) -> Option<f32> {
    ooxml::lengths::points(n.attr(k)?, 20.).map(|v| v.clamp(-3000., 3000.))
}
/// The size of letters, which counts in half points.
fn half_points(n: &Node) -> Option<f32> {
    ooxml::lengths::points(n.attr("val")?, 2.)
}

pub fn shadow(n: &Node, t: &Theme) -> Option<Color> {
    let con = |theme: &str, dir: &str, tint_amount: &str, shadow: &str| {
        n.attr(theme)
            .and_then(|x| t.by_name(x))
            .map(|c| vary(c, n.attr(tint_amount), n.attr(shadow)))
            .or_else(|| n.attr(dir).and_then(hex))
    };
    let background = con("themeFill", "fill", "themeFillTint", "themeFillShade");
    match n.attr("val").and_then(ooxml::shade::ink) {
        Some(k) => Some(ooxml::shade::blend(k, con("themeColor", "color", "themeTint", "themeShade"), background)),
        None => background,
    }
}

pub fn color(n: &Node, t: &Theme) -> Option<Color> {
    n.attr("themeColor")
        .and_then(|x| t.by_name(x))
        .map(|c| vary(c, n.attr("themeTint"), n.attr("themeShade")))
        .or_else(|| n.attr("val").and_then(hex))
}

/// `Some(None)` is a border removed on purpose.
pub fn side(n: Option<&Node>, t: &Theme) -> Option<Option<Side>> {
    let n = n?;
    let style = match n.attr("val")? {
        "nil" | "none" => return Some(None),
        v if ooxml::word_fields::compound_border(v, 1.).is_some() => BorderStyle::Double,
        "dotted" => BorderStyle::Points,
        v if v.to_ascii_lowercase().contains("dash") => BorderStyle::Dashed,
        _ => BorderStyle::Simple,
    };
    let c = n
        .attr("themeColor")
        .and_then(|x| t.by_name(x))
        .map(|c| vary(c, n.attr("themeTint"), n.attr("themeShade")))
        .or_else(|| n.attr("color").and_then(hex))
        .unwrap_or(0);
    let width = n.num::<f32>("sz").filter(|v| v.is_finite()).unwrap_or(4.) / 8.;
    Some(Some(Side {
        thickness: n.attr("val").and_then(|v| ooxml::word_fields::compound_border(v, width)).unwrap_or(width).clamp(0.25, 12.),
        color: c,
        style,
        space: n.num::<f32>("space").filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 31.),
    }))
}

pub fn align(v: &str) -> Align {
    match v {
        "center" => Align::Center,
        "right" | "end" => Align::Right,
        "both" | "lowKashida" | "mediumKashida" | "highKashida" => Align::Justified,
        "distribute" => Align::JustifiedAll,
        "thaiDistribute" => Align::Justified,
        _ => Align::Left,
    }
}

/// Elements of a style that count: those of Word have a few hundreds at most, and all of them are gone over
/// for each paragraph and each table that has it.
const MOST: usize = 2_000;
fn within_reason(n: &Node) -> Node {
    fn cut(n: &mut Node, left: &mut usize) {
        n.children.truncate(*left);
        *left -= n.children.len();
        n.children.iter_mut().for_each(|c| cut(c, left));
    }
    fn count(n: &Node) -> usize {
        n.children.iter().map(|c| 1 + count(c)).sum()
    }
    let mut o = n.clone();
    if count(n) > MOST {
        cut(&mut o, &mut { MOST });
    }
    o
}

impl Styles {
    pub fn read(n: Option<&Node>, theme: Theme) -> Styles {
        let mut e = Styles {
            theme,
            nodes: HashMap::new(),
            def_r: None,
            def_p: None,
            default_para: None,
            default_table: None,
            cache: HashMap::new(),
        };
        let Some(n) = n else { return e };
        let d = n.child("docDefaults");
        e.def_r = d.and_then(|d| d.path(&["rPrDefault", "rPr"])).map(within_reason);
        e.def_p = d.and_then(|d| d.path(&["pPrDefault", "pPr"])).map(within_reason);
        for s in n.all_items("style") {
            let Some(id) = s.attr("styleId") else { continue };
            if matches!(s.attr("default"), Some("1" | "true")) {
                match s.attr("type") {
                    Some("paragraph") => e.default_para = Some(id.into()),
                    Some("table") => e.default_table = Some(id.into()),
                    _ => {}
                }
            }
            e.nodes.insert(id.into(), within_reason(s));
        }
        e
    }

    /// Style and its ancestors, from the most general to the most specific. Breaks cycles.
    pub fn string(&self, id: &str) -> Vec<&Node> {
        let mut v: Vec<&Node> = vec![];
        let mut a = self.nodes.get(id);
        while let Some(n) = a {
            if v.len() > 64 || v.iter().any(|x| std::ptr::eq(*x, n)) {
                break;
            }
            v.push(n);
            a = n.child("basedOn").and_then(|b| b.attr("val")).and_then(|b| self.nodes.get(b));
        }
        v.reverse();
        v
    }

    pub fn num_of(&self, id: &str) -> Option<i64> {
        self.nodes.get(id)?.path(&["pPr", "numPr", "numId"])?.num("val")
    }

    pub fn base(&self) -> (PropP, PropC) {
        let (mut p, mut c) = (PropP::default(), PropC::default());
        if let Some(n) = &self.def_p {
            self.apply_para(&mut p, n);
        }
        if let Some(n) = &self.def_r {
            self.apply_char(&mut c, n);
        }
        (p, c)
    }

    /// Properties of the paragraph style. `table`: those imposed by the style of the table that contains it.
    pub fn paragraph(&mut self, id: Option<&str>, table: &[&Node]) -> (PropP, PropC) {
        let id = id.filter(|i| self.nodes.contains_key(*i)).or(self.default_para.as_deref()).unwrap_or("").to_string();
        if table.is_empty() {
            if let Some(x) = self.cache.get(&id) {
                return x.clone();
            }
        }
        let (mut p, mut c) = self.base();
        for t in table {
            if let Some(n) = t.child("pPr") {
                self.apply_para(&mut p, n);
            }
            if let Some(n) = t.child("rPr") {
                self.apply_char(&mut c, n);
            }
        }
        let normal = self.default_para.clone().unwrap_or_default();
        for n in self.string(&id) {
            // The table style beats what the normal style only repeats from the defaults.
            let is_normal = n.attr("styleId") == Some(&normal);
            if let Some(x) = n.child("pPr") {
                self.apply_para(&mut p, x);
            }
            if let Some(x) = n.child("rPr") {
                if is_normal && !table.is_empty() {
                    let (size, color) = (c.size, c.color);
                    self.apply_char(&mut c, x);
                    if table.iter().any(|t| t.path(&["rPr", "sz"]).is_some()) {
                        c.size = size;
                    }
                    c.color = color.or(c.color);
                } else {
                    self.apply_char(&mut c, x);
                }
            }
        }
        p.style = id.clone();
        if table.is_empty() {
            self.cache.insert(id, (p.clone(), c.clone()));
        }
        (p, c)
    }

    /// The letters of the text and of the headings that there are.
    pub fn usual(&mut self) -> crate::UsualLetters {
        let text = self.paragraph(None, &[]).1;
        let headings = self.cache.iter().filter(|x| x.1 .0.outline.is_some()).map(|(k, x)| (k.clone(), x.1.clone())).collect();
        crate::UsualLetters { text, headings }
    }

    pub fn character(&self, c: &mut PropC, id: &str) {
        for n in self.string(id) {
            if let Some(x) = n.child("rPr") {
                self.apply_char(c, x);
            }
        }
    }

    pub fn apply_char(&self, c: &mut PropC, n: &Node) {
        for x in &n.children {
            let v = x.attr("val");
            match &*x.name {
                "rFonts" => {
                    let from_theme = |k: &str| {
                        x.attr(k).map(|t| if t.starts_with("major") { self.theme.major.clone() } else { self.theme.minor.clone() })
                    };
                    let f = from_theme("asciiTheme")
                        .or_else(|| x.attr("ascii").map(Into::into))
                        .or_else(|| from_theme("hAnsiTheme"))
                        .or_else(|| x.attr("hAnsi").map(Into::into));
                    if let Some(f) = f.filter(|f| !f.is_empty()) {
                        crate::letters::font(c, &f);
                    }
                    if let Some(f) = x.attr("cs").filter(|f| !f.is_empty() && f.len() <= crate::letters::MAX_NAME) {
                        c.cs_font = Some(f.into());
                    }
                }
                "szCs" => {
                    if let Some(t) = half_points(x).filter(|t| *t > 0.) {
                        c.cs_size = Some(t.clamp(1., 1638.));
                    }
                }
                "bCs" => c.cs_bold = Some(x.active()),
                "iCs" => c.cs_italic = Some(x.active()),
                "rtl" => c.rtl = x.active(),
                "sz" => {
                    if let Some(t) = half_points(x).filter(|t| *t > 0.) {
                        c.size = t.clamp(1., 1638.);
                    }
                }
                "b" => c.bold = x.active(),
                "i" => c.italic = x.active(),
                "strike" => c.strike = x.active(),
                "dstrike" => c.double_strike = x.active(),
                "caps" => c.caps = x.active(),
                "smallCaps" => c.small_caps = x.active(),
                "outline" => c.fx.outline = x.active(),
                "shadow" => c.fx.shadow = x.active(),
                "emboss" if x.active() => c.fx.relief = 1,
                "imprint" if x.active() => c.fx.relief = -1,
                "emboss" if c.fx.relief > 0 => c.fx.relief = 0,
                "imprint" if c.fx.relief < 0 => c.fx.relief = 0,
                "w" => c.fx.stretch = x.attr("val").and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).filter(|v| *v > 0.).map_or(100, |v| (v.round() as u16).clamp(*STRETCHES.start(), *STRETCHES.end())),
                "bdr" => c.fx.border = side(Some(x), &self.theme).flatten(),
                "em" => c.fx.emphasis = v.and_then(|v| crate::Emphasis::ALL.iter().find(|e| e.0 == v)).map_or_else(Default::default, |e| e.1),
                "vanish" => c.hidden = x.active(),
                // After `noProof` in the same rPr comes `lang`, which does not cancel it.
                "noProof" if x.active() => c.lang = crate::lang::NO_PROOFING,
                "noProof" if c.lang == crate::lang::NO_PROOFING => c.lang = crate::lang::UNSPECIFIED,
                "lang" if c.lang != crate::lang::NO_PROOFING => {
                    if let Some(n) = v.map(crate::lang::number).filter(|n| *n != crate::lang::UNSPECIFIED) {
                        c.lang = n;
                    }
                }
                "overline" => c.overline = line_kind(v).map(|k| (k, x.attr("color").and_then(hex))),
                "u" => {
                    c.underline = line_kind(v);
                    c.underline_color = if x.attr("themeColor").is_some() { color(x, &self.theme) } else { x.attr("color").and_then(hex) };
                }
                "color" => c.color = color(x, &self.theme),
                "highlight" => {
                    c.background = Some(match v.unwrap_or("none") {
                        "yellow" => 0xFFFF00,
                        "green" => 0x00FF00,
                        "cyan" => 0x00FFFF,
                        "magenta" => 0xFF00FF,
                        "blue" => 0x0000FF,
                        "red" => 0xFF0000,
                        "darkBlue" => 0x000080,
                        "darkCyan" => 0x008080,
                        "darkGreen" => 0x008000,
                        "darkMagenta" => 0x800080,
                        "darkRed" => 0x800000,
                        "darkYellow" => 0x808000,
                        "darkGray" => 0x808080,
                        "lightGray" => 0xC0C0C0,
                        "black" => 0,
                        "white" => 0xFFFFFF,
                        // What is behind it stays.
                        _ => {
                            if std::mem::take(&mut c.marked) {
                                c.background = c.behind;
                            }
                            continue;
                        }
                    });
                    c.marked = true;
                }
                // The highlighting is seen over it.
                "shd" => {
                    c.behind = shadow(x, &self.theme);
                    if !c.marked {
                        c.background = c.behind;
                    }
                }
                "vertAlign" => {
                    c.position = match v {
                        Some("superscript") => 1,
                        Some("subscript") => -1,
                        _ => 0,
                    }
                }
                "position" => c.raise = half_points(x).unwrap_or(0.).clamp(-100., 100.),
                "kern" => c.kern = half_points(x).unwrap_or(0.).clamp(0., 1638.),
                "spacing" => c.char_spacing = twips(x, "val").unwrap_or(0.).clamp(-20., 100.),
                n => crate::letters::apply(c, n, x),
            }
        }
    }

    pub fn apply_para(&self, p: &mut PropP, n: &Node) {
        for x in &n.children {
            let v = x.attr("val");
            match &*x.name {
                "jc" => {
                    p.align = align(v.unwrap_or(""));
                    // Word has no word for it.
                    if p.align == Align::Justified && x.attr("last") == Some("center") {
                        p.align = Align::JustifiedCenter;
                    }
                }
                "ind" => {
                    if let Some(i) = twips(x, "left").or(twips(x, "start")) {
                        p.left = i;
                    }
                    if let Some(i) = twips(x, "right").or(twips(x, "end")) {
                        p.right = i;
                    }
                    if let Some(i) = twips(x, "hanging") {
                        p.first_line = -i;
                    } else if let Some(i) = twips(x, "firstLine") {
                        p.first_line = i;
                    }
                }
                "spacing" => {
                    let on = |k: &str| matches!(x.attr(k), Some("1" | "true" | "on"));
                    if on("beforeAutospacing") {
                        p.before = 14.;
                    } else if let Some(i) = twips(x, "before") {
                        p.before = i.max(0.);
                    }
                    if on("afterAutospacing") {
                        p.after = 14.;
                    } else if let Some(i) = twips(x, "after") {
                        p.after = i.max(0.);
                    }
                    if let Some(l) = x.attr("line").and_then(|l| ooxml::lengths::points(l, 20.)).map(|l| (l * 20.).min(1e6)).filter(|l| *l > 0.) {
                        p.line_spacing = match x.attr("lineRule") {
                            Some("exact") => LineRule::Exact((l / 20.).max(1.)),
                            Some("atLeast") => LineRule::AtLeast(l / 20.),
                            _ => LineRule::Multiple((l / 240.).clamp(0.06, 132.)),
                        };
                        // What OpenDocument adds, if what stands for it is still as it was written.
                        let added = x.attr("added").and_then(|a| a.split_once('/')).filter(|a| a.1.parse() == Ok(l)).and_then(|a| a.0.parse::<f32>().ok());
                        if let Some(v) = added.filter(|v| *v >= 0. && matches!(p.line_spacing, LineRule::Multiple(_))) {
                            p.line_spacing = LineRule::Added((v / 20.).min(1500.));
                        }
                    }
                }
                "contextualSpacing" => p.contextual = x.active(),
                "keepNext" => p.keep_next = x.active(),
                "keepLines" => p.keep_lines = x.active(),
                "pageBreakBefore" => p.page_break_before = x.active(),
                "widowControl" => p.widow_control = x.active(),
                "outlineLvl" => p.outline = x.num::<u8>("val").filter(|n| *n < 9),
                "framePr" => {
                    p.drop_cap = crate::typography::drop_cap(x);
                    p.frame = crate::typography::frame(x).filter(|_| p.drop_cap.is_none()).map(Into::into);
                }
                "suppressAutoHyphens" => p.no_hyphenation = x.active(),
                "suppressLineNumbers" => p.no_line_numbers = x.active(),
                "snapToGrid" => p.no_grid = !x.active(),
                "spaces" => {
                    let n = |k: &str, was: u16| x.num::<u16>(k).filter(|v| (1..=1000).contains(v)).unwrap_or(was);
                    let was = p.word_spaces.unwrap_or_default();
                    p.word_spaces = Some(crate::WordSpaces { min: n("min", was.min), wanted: n("wanted", was.wanted), max: n("max", was.max) });
                }
                "bidi" => p.rtl = x.active(),
                "shd" => {
                    p.background = shadow(x, &self.theme);
                    p.gradient = x.attr("gradient").filter(|_| p.background.is_some()).and_then(ooxml::shade::Gradient::from_word).map(Arc::new);
                }
                "pBdr" => {
                    for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                        if let Some(l) = side(x.child(k), &self.theme) {
                            p.borders[i] = l;
                        }
                    }
                    if let Some(l) = side(x.child("between"), &self.theme) {
                        p.border_between = l;
                    }
                    // Word gives it to the whole box.
                    let mut of = ["top", "right", "bottom", "left"].iter().filter_map(|k| x.child(k)).peekable();
                    if of.peek().is_some() {
                        p.border_shadow = of.any(|k| matches!(k.attr("shadow"), Some("1" | "true" | "on")));
                    }
                }
                "tabs" => {
                    // What is cleared is what was there, and not a stop of this same list almost in
                    // the same place, wherever it is said.
                    let clears = |t: &Node| matches!(t.attr("val"), Some("clear" | "bar"));
                    for pos in x.all_items("tab").filter(|t| clears(t)).filter_map(|t| twips(t, "pos")) {
                        p.tabs.retain(|y| (y.pos - pos).abs() > 0.5);
                    }
                    for t in x.all_items("tab").filter(|t| !clears(t)) {
                        let Some(pos) = twips(t, "pos") else { continue };
                        p.tabs.retain(|y| (y.pos - pos).abs() > 0.5);
                        let kind = t.attr("val").unwrap_or("left");
                        p.tabs.push(TabStop {
                            pos,
                            kind: align(kind),
                            decimal: kind == "decimal",
                            leader: match t.attr("leader") {
                                Some("dot") => Some('.'),
                                Some("middleDot") => Some('·'),
                                Some("hyphen") => Some('-'),
                                Some("underscore" | "heavy") => Some('_'),
                                // Any other sign, which only OpenDocument has.
                                Some(c) if c.chars().count() == 1 => c.chars().next().filter(|c| !c.is_control() && *c != ' '),
                                _ => None,
                            },
                        });
                    }
                    p.tabs.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
                    p.tabs.truncate(200);
                }
                "numPr" => {
                    let id = x.child("numId").and_then(|i| i.num::<i64>("val"));
                    let l = x.child("ilvl").and_then(|i| i.num::<usize>("val"));
                    let ant = p.num;
                    p.num = match (id, l) {
                        (Some(0), _) => None,
                        (Some(i), l) => Some((i, l.unwrap_or(0).min(8))),
                        (None, Some(l)) => ant.map(|a| (a.0, l.min(8))),
                        _ => ant,
                    };
                }
                _ => {}
            }
        }
    }
}

/// The kind of an underline or overline, by its name.
fn line_kind(v: Option<&str>) -> Option<Underline> {
    match v {
        None | Some("none") => None,
        Some("double") => Some(Underline::Double),
        Some("words") => Some(Underline::Words),
        Some("thick") => Some(Underline::Thick),
        Some(s) if s.starts_with("dotted") => Some(Underline::Points),
        Some(s) if s.to_ascii_lowercase().contains("dash") || s.starts_with("dot") => Some(Underline::Dashed),
        Some(s) if s.starts_with("wav") => Some(Underline::Wave),
        _ => Some(Underline::Simple),
    }
}
