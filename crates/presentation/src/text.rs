//! Text of shapes: paragraphs with bullets, autofit and alignment.
use crate::{emu, is_true, Checkpoint, Fit, Slide, GlyphInfo, Batch, ParaInfo, Spacing, TextFrame, Way};
use render::{Face, Color, Shape, Fonts, Command, Dash, LetterLook};
use layout::{letter_space, wave, PageLink, PageText, After};
use document::Underline;
use ooxml::{odf_lines::OdfLines, xml::Node};
use std::sync::Arc;

mod leaders;
mod stacked;

/// Size of the small capitals.
const SMALL: f32 = 0.8;

/// What of the letters only ODF says, in the extension of its `rPr`.
#[derive(Clone, Copy)]
struct Kept {
    /// How wide they are, 1 as in their font.
    wide: f32,
    relief: i8,
    /// Only the outline of the letters.
    hollow: bool,
    /// The line around those that are not, with its thickness in ems.
    rim: Option<(Color, f32)>,
    shadow: bool,
    /// The line over them.
    over: ooxml::letter_fx::Overline,
    /// How much is not seen through them, in per cent, and their colour then: `Char::color` is mixed.
    opacity: u8,
    pure: Color,
    /// The size of raised and lowered letters, as a part of the others.
    raised: f32,
    /// How much they were raised when that was said, as a percentage: another height has the usual size.
    at: i32,
}
/// The size of raised and lowered letters when nobody says.
const USUAL_RAISED: f32 = 0.66;
/// How far a line goes over its baseline and under it when it does not depend on the font.
const EVEN: (f32, f32) = (1., 0.2);
impl Default for Kept {
    fn default() -> Kept {
        Kept { wide: 1., relief: 0, hollow: false, rim: None, shadow: false, over: None, opacity: 100, pure: 0, raised: USUAL_RAISED, at: 0 }
    }
}
impl Kept {
    fn of(rpr: &Node) -> Option<Kept> {
        let v = rpr.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some("urn:rustyoffice:odf"))?.child("odf")?.attr("letters")?;
        let mut o = Kept { over: ooxml::letter_fx::overline(v), ..Default::default() };
        let part = |v: &str| v.strip_suffix('%').and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| (1.0..=1000.).contains(v)).map(|v| v / 100.);
        for (k, v) in v.split(';').take(32).filter_map(|p| p.split_once('=')) {
            match k {
                "style:text-scale" => o.wide = part(v).unwrap_or(1.),
                "style:font-relief" => o.relief = if v == "embossed" { 1 } else { -1 },
                "style:text-position" => {
                    let mut v = v.split_whitespace();
                    o.at = match v.next() {
                        Some("super") => 33,
                        Some("sub") => -33,
                        x => x.and_then(|x| x.strip_suffix('%')?.parse::<f32>().ok()).unwrap_or(0.) as i32,
                    };
                    o.raised = v.next().and_then(part).unwrap_or(0.58);
                }
                _ => {}
            }
        }
        Some(o)
    }
    fn dress(&self, shaped: &Arc<Shape>, gap: f32) -> Arc<Shape> {
        if self.wide == 1. && self.relief == 0 && !self.hollow && self.rim.is_none() && !self.shadow && self.opacity >= 100 {
            return letter_space(shaped, gap);
        }
        Arc::new(shaped.dressed(LetterLook { stretch: self.wide, relief: self.relief, outline: self.hollow, rim: self.rim, shadow: self.shadow, opacity: self.opacity }, gap))
    }
}
/// Look of a run of text.
#[derive(Clone)]
struct Char {
    face: Arc<Face>,
    size: f32,
    color: Color,
    rise: f32,
    /// Part of the letter size it is raised, as written.
    base: f32,
    underline: Option<Underline>,
    underline_color: Option<Color>,
    kept: Kept,
    /// 0 none, 1 single, 2 double.
    strike: u8,
    /// 0 as written, 1 capitals, 2 small capitals, and if it is a small one of these.
    caps: u8,
    small: bool,
    /// After each letter.
    spacing: f32,
    background: Option<Color>,
    link: Option<Arc<str>>,
    /// The requested family, not the one used in its place.
    family: Arc<str>,
    bold: bool,
    italic: bool,
    scale: f32,
    /// Position of its run among the paragraph's children.
    run: u32,
    /// What a field says: nobody wrote it here.
    computed: bool,
    /// Language, as `document::lang` counts them.
    lang: u16,
}
impl Char {
    /// The colour they are painted with, before what is seen through them.
    fn ink(&self) -> Color {
        if self.kept.opacity < 100 { self.kept.pure } else { self.color }
    }
    /// Fields are not spell checked.
    fn source(&self) -> layout::SourcePos {
        layout::SourcePos { lang: if self.computed { document::lang::NO_PROOFING } else { self.lang }, ..Default::default() }
    }
    fn info(&self) -> GlyphInfo {
        let size = if self.rise != 0. { self.size / self.kept.raised } else { self.size } / if self.small { SMALL } else { 1. };
        GlyphInfo { font: self.family.to_string(), size: (size / self.scale * 10.).round() / 10., bold: self.bold, italic: self.italic, underline: self.underline.is_some(), strike: self.strike > 0, color: self.ink(), rise: (self.base * 100.).round().clamp(-100., 100.) as i8, line: self.underline, line_color: self.underline_color, double_strike: self.strike == 2, caps: self.caps, spacing: (self.spacing / self.scale * 100.).round() / 100., fill: self.background, outline: self.kept.hollow, shadow: self.kept.shadow, overline: self.kept.over, opacity: self.kept.opacity, lang: self.lang }
    }
}
enum Piece {
    /// Text, width without the trailing spaces, full width and whether it can be broken after it.
    /// `begin` and `end` are bytes of the paragraph's logical text, for the cursor.
    Word { letter: usize, text: String, useful: f32, width: f32, short: bool, begin: usize, end: usize },
    /// An equation, with the letters whose size and colour it has.
    Equation(usize, crate::equation::Placed),
    /// The letters it is written with.
    Tab(usize),
    Break,
}
#[derive(Default)]
struct Line {
    /// Position, piece and width.
    pieces: Vec<(f32, usize, f32)>,
    width: f32,
    asc: f32,
    desc: f32,
    /// What it has over it so as to be as tall as it is asked.
    over: f32,
    /// Ends with a break or is the last one of the paragraph.
    end: bool,
}
struct Paragraph {
    letters: Vec<Char>,
    pieces: Vec<Piece>,
    lines: Vec<Line>,
    bullet: Option<(Char, Arc<Shape>)>,
    /// The picture that takes the place of the bullet, with its width and height.
    picture: Option<(Arc<Vec<u8>>, f32, f32)>,
    left: f32,
    right: f32,
    indent: f32,
    before: f32,
    after: f32,
    align: u8,
    /// Proportion or fixed measurement.
    inter: Result<f32, f32>,
    /// Its lines have something added over them, instead of the least height.
    adds: bool,
    /// Only when editing: its number, the logical text and what has to be shown in the toolbar.
    para: usize,
    logical: String,
    info: Option<ParaInfo>,
    /// The font of what is typed in an empty paragraph.
    is_blank: Option<Char>,
    /// Right to left (`rtl="1"`): it starts on the right; `align` is still the side that is seen.
    rtl: bool,
    /// Its pieces have to be put in visual order: right to left, or with Arabic, Hebrew...
    bidi: bool,
    /// Then, the direction of each byte of its text and where each piece starts in it. It is that of
    /// the whole paragraph: what starts a line depends on what ended the one before.
    levels: (Vec<u8>, Vec<usize>),
    /// The tabs that are filled, by their piece, and what with.
    leaders: Vec<(usize, char)>,
}

/// What the text inherits, from the most specific to the most general.
pub(crate) struct Inheritance<'a> {
    pub lists: Vec<&'a Node>,
    pub bodies: Vec<&'a Node>,
    /// Colour from the shape's style, ahead of the lists from the one where it is stated.
    pub color: Option<(usize, Color)>,
    pub bold: Option<bool>,
    /// Turned over, as its shape is upside down.
    pub over: bool,
}

fn level(l: &Node, n: usize) -> Option<&Node> {
    const N: [&str; 9] = ["lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr", "lvl8pPr", "lvl9pPr"];
    l.child(N[n.min(8)]).or_else(|| l.child("defPPr"))
}
impl crate::Engine<'_> {
    /// What there is between two paragraphs, apart from what `over` puts already over the first line.
    fn gap(&self, above: &Paragraph, p: &Paragraph) -> f32 {
        if !self.greatest_gap {
            return p.before + above.after;
        }
        let over = p.lines.first().map_or(0., |l| if p.adds { l.over } else { 0. });
        (p.before.max(above.after) - over).max(0.)
    }
}
fn ratio(n: &Node) -> Option<Result<f32, f32>> {
    if let Some(p) = n.child("spcPct").and_then(|p| percent(p.attr("val")?)) {
        return Some(Ok(p));
    }
    n.child("spcPts").and_then(|p| p.num::<f32>("val")).map(|p| Err((p / 100.).clamp(0., 2000.)))
}
/// `90000` or `90%`.
fn percent(s: &str) -> Option<f32> {
    let v = match s.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()? / 100.,
        None => s.parse::<f32>().ok()? / 100_000.,
    };
    v.is_finite().then(|| v.clamp(0., 20.))
}
/// A bullet as it is seen: in symbol fonts the ordinary letter is a drawing too.
fn shown_sign(c: &str, font: Option<&str>) -> String {
    let symbols = font.is_some_and(|f| f.contains("ngdings") || f == "Symbol");
    c.chars().map(|c| if symbols && (c as u32) < 0x100 { document::symbol(char::from_u32(0xF000 + c as u32).unwrap_or(c)) } else { document::symbol(c) }).collect()
}
/// The first three of a kind of number.
pub fn number_sample(kind: &str) -> String {
    [1, 2, 3].map(|n| numeral(n, kind)).join(" ")
}
/// The number in a circle, that is one letter; those without one go alone.
fn circled(n: i64, black: bool) -> String {
    let from = |first: u32, one: i64| char::from_u32(first + (n - one) as u32).map(String::from);
    let c = match n {
        1..=10 if black => from(0x2776, 1),
        11..=20 if black => from(0x24EB, 11),
        1..=20 => from(0x2460, 1),
        21..=35 => from(0x3251, 21),
        36..=50 => from(0x32B1, 36),
        _ => None,
    };
    c.unwrap_or_else(|| n.to_string())
}
pub(crate) fn numeral(n: i64, kind: &str) -> String {
    if kind.starts_with("circleNum") {
        return circled(n, kind.contains("Black"));
    }
    let f = if kind.starts_with("alphaLc") {
        "lowerLetter"
    } else if kind.starts_with("alphaUc") {
        "upperLetter"
    } else if kind.starts_with("romanLc") {
        "lowerRoman"
    } else if kind.starts_with("romanUc") {
        "upperRoman"
    } else {
        "decimal"
    };
    let t = document::number(n, f);
    if kind.ends_with("ParenBoth") {
        format!("({t})")
    } else if kind.ends_with("ParenR") {
        format!("{t})")
    } else if kind.ends_with("Plain") {
        t
    } else {
        format!("{t}.")
    }
}

/// How the text sits in its shape: what the shape says, or else what it inherits.
fn standing(vert: Option<&str>) -> f32 {
    match vert {
        Some("vert" | "eaVert" | "mongolianVert") => 90.,
        Some("vert270") => -90.,
        _ => 0.,
    }
}
/// How much a text is turned in its shape, clockwise: because it stands up, and besides.
pub(crate) fn own_turn(bodies: &[&Node]) -> f32 {
    let body = |k: &str| bodies.iter().find_map(|c| c.attr(k));
    standing(body("vert")) + body("rot").and_then(|r| r.parse::<f32>().ok()).filter(|r| r.is_finite()).map_or(0., |r| r / 60_000. % 360.)
}
pub(crate) fn frame(bodies: &[&Node]) -> TextFrame {
    let attr = |k: &str| bodies.iter().find_map(|c| c.attr(k));
    let length = |k: &str, d: f32| bodies.iter().find(|c| c.attr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(-500., 4000.);
    let fit = bodies.iter().find_map(|c| c.children.iter().find_map(|h| match &*h.name {
        "noAutofit" => Some(Fit::None),
        "normAutofit" => Some(Fit::Shrink),
        "spAutoFit" => Some(Fit::Grow),
        _ => None,
    }));
    TextFrame {
        insets: [length("lIns", 7.2), length("tIns", 3.6), length("rIns", 7.2), length("bIns", 3.6)],
        fit: fit.unwrap_or_default(),
        wrap: attr("wrap") != Some("none"),
        anchor: match attr("anchor") {
            Some("ctr") => 1,
            Some("b") => 2,
            _ => 0,
        },
        centered: is_true(attr("anchorCtr")),
        way: match attr("vert") {
            Some("vert" | "eaVert" | "mongolianVert") => Way::Down,
            Some("vert270") => Way::Up,
            Some("wordArtVert" | "wordArtVertRtl") => Way::Stacked,
            _ => Way::Level,
        },
        columns: attr("numCol").and_then(|c| c.parse::<u8>().ok()).unwrap_or(1).clamp(1, 16),
        gap: length("spcCol", 0.).max(0.),
    }
}
/// Sizes tried to make a text fit: part of the letter size and what the lines lose.
pub(crate) const SCALES: [(f32, f32); 13] = [(1., 0.), (1., 0.1), (0.925, 0.1), (0.85, 0.1), (0.85, 0.2), (0.775, 0.2), (0.7, 0.2), (0.625, 0.2), (0.55, 0.2), (0.475, 0.2), (0.4, 0.2), (0.325, 0.2), (0.25, 0.2)];

/// What the margins of a text leave of its box.
pub(crate) fn inside(bodies: &[&Node], [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let margin = |k: &str, d: f32| bodies.iter().find(|c| c.attr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(-500., 500.);
    let (l, t) = (margin("lIns", 7.2), margin("tIns", 3.6));
    [x + l, y + t, (w - l - margin("rIns", 7.2)).max(1.), (h - t - margin("bIns", 3.6)).max(1.)]
}
/// The size the file says the text is drawn at because it would not fit, and whether it is to be
/// found here: it asks for the text to fit but whoever wrote it did not say how small.
fn fit_scale(bodies: &[&Node]) -> ((f32, f32), bool) {
    let own = bodies.first().and_then(|c| c.child("normAutofit"));
    let pct = |k: &str| own.and_then(|n| n.attr(k)).and_then(percent);
    match (pct("fontScale"), pct("lnSpcReduction")) {
        (None, None) => {
            // Only if the shape itself asks: a placeholder that inherits it is written with its
            // scale as soon as it needs one.
            (SCALES[0], own.is_some())
        }
        // Either may go alone: the other stays whole.
        (s, l) => ((s.unwrap_or(1.).clamp(0.1, 1.), l.unwrap_or(0.).clamp(0., 0.9)), false),
    }
}

/// The language some letters are in, from what `rPr` says.
pub(crate) fn language(lang: Option<&str>, no_proof: Option<&str>) -> u16 {
    if crate::is_true(no_proof) { document::lang::NO_PROOFING } else { lang.map_or(document::lang::UNSPECIFIED, document::lang::number) }
}
impl Slide<'_, '_> {
    /// `own_items` are the levels that come ahead of the style's colour.
    fn letter(&mut self, r: Option<&Node>, h: &Inheritance, lvl: &[&Node], own_items: usize, scale: f32) -> Char {
        let defs: Vec<&Node> = r.into_iter().chain(lvl.iter().filter_map(|n| n.child("defRPr"))).collect();
        let attr = |k: &str| defs.iter().find_map(|d| d.attr(k));
        let size = attr("sz").and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite()).map_or(18., |s| s / 100.).clamp(1., 1000.);
        // LibreOffice draws whole points when it looks for the size itself.
        let scale = if self.m.finds_size && scale < 1. { (size * scale + 0.001).round().max(1.) / size } else { scale };
        let size = size * scale;
        let bold = r.and_then(|r| r.attr("b")).map(|b| b == "1" || b == "true").or(h.bold).unwrap_or_else(|| matches!(attr("b"), Some("1" | "true")));
        let italic = matches!(attr("i"), Some("1" | "true"));
        let latin = defs.iter().find_map(|d| d.child("latin").and_then(|l| l.attr("typeface"))).unwrap_or("+mn-lt");
        let symbols = r.and_then(|r| r.child("sym")).and_then(|s| s.attr("typeface"));
        let family = match symbols.unwrap_or(latin) {
            s if s.starts_with("+mj") => self.theme.major.clone(),
            s if s.starts_with("+mn") => self.theme.minor.clone(),
            s => s.to_string(),
        };
        let link = r.and_then(|r| r.child("hlinkClick")).and_then(|h| crate::link::target(h, &self.rels));
        let fill = |d: &&Node| {
            // Of hollow letters, that of their outline.
            let s = ooxml::letter_fx::hollow_ink(d).or_else(|| d.child("solidFill")).or_else(|| d.path(&["gradFill", "gsLst", "gs"]))?;
            self.theme.color_alpha(s, None)
        };
        let cut = if h.color.is_some() { lvl[..own_items].iter().filter(|n| n.child("defRPr").is_some()).count() + r.is_some() as usize } else { usize::MAX };
        let color = defs.iter().take(cut).find_map(fill).or(h.color.map(|c| (c.1, 1.))).or_else(|| defs.iter().skip(cut.min(defs.len())).find_map(fill));
        let color = if link.is_some() && !r.is_some_and(ooxml::link::own_colour) { self.theme.by_name("hlink").map(|c| (c, 1.)).or(color) } else { color };
        let mut kept = defs.iter().find_map(|d| Kept::of(d)).unwrap_or_default();
        kept.hollow = defs.iter().find(|d| d.children.iter().any(|c| c.name.ends_with("Fill"))).is_some_and(|d| ooxml::letter_fx::hollow_ink(d).is_some());
        kept.rim = defs.iter().find(|d| d.child("ln").is_some()).and_then(|d| ooxml::letter_fx::rim(d)).and_then(|(f, w)| Some((self.theme.color_dml(f)?, w * scale / size.max(0.1)))).filter(|_| !kept.hollow);
        kept.shadow = defs.iter().find_map(|d| d.child("effectLst")).is_some_and(ooxml::letter_fx::has_shadow);
        let color = color.map(|(c, a)| {
            (kept.opacity, kept.pure) = ((a * 100.).round().clamp(0., 100.) as u8, c);
            if a < 1. { ooxml::theme::mix(self.background, c, a) } else { c }
        });
        let rise = attr("baseline").and_then(percent_sign).unwrap_or(0.);
        if (rise * 100. - kept.at as f32).abs() > 0.5 {
            kept.raised = USUAL_RAISED;
        }
        Char {
            family: family.as_str().into(),
            bold,
            italic,
            scale,
            face: self.m.face(&family, bold, italic),
            color: color.unwrap_or_else(|| self.theme.colors[0]),
            rise: rise * size,
            base: rise,
            size: if rise != 0. { size * kept.raised } else { size },
            kept,
            underline: match attr("u") {
                // PowerPoint underlines every link, and LibreOffice only those that say so.
                Some("none") if self.m.font_lines => None,
                u => u.and_then(Underline::from_drawing).or(link.is_some().then_some(Underline::Simple)),
            },
            underline_color: defs.iter().find_map(|d| d.path(&["uFill", "solidFill"]).or_else(|| d.path(&["uLn", "solidFill"]))).and_then(|f| self.theme.color_dml(f)),
            strike: match attr("strike") {
                None | Some("noStrike") => 0,
                Some("dblStrike") => 2,
                _ => 1,
            },
            caps: match attr("cap") {
                Some("all") => 1,
                Some("small") => 2,
                _ => 0,
            },
            small: false,
            spacing: attr("spc").and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite()).map_or(0., |s| (s / 100.).clamp(-200., 200.)) * scale,
            background: r.and_then(|r| r.child("highlight")).and_then(|h| self.theme.color_dml(h)),
            link,
            run: 0,
            computed: false,
            lang: language(attr("lang"), attr("noProof")),
        }
    }

    fn paragraph(&mut self, p: &Node, h: &Inheritance, counts: &mut [i64; 9], scale: (f32, f32), width: f32) -> Paragraph {
        let own = p.child("pPr");
        let n = own.and_then(|p| p.num::<usize>("lvl")).unwrap_or(0).min(8);
        let lvl: Vec<&Node> = h.lists.iter().filter_map(|l| level(l, n)).collect();
        let own_items = h.lists.iter().take(h.color.map_or(0, |c| c.0)).filter(|l| level(l, n).is_some()).count();
        let all_items: Vec<&Node> = own.into_iter().chain(lvl.iter().copied()).collect();
        let length = |k: &str| all_items.iter().find_map(|d| d.attr(k).map(|_| emu(d, k))).unwrap_or(0.).clamp(-2000., 2000.);
        let child = |k: &str| all_items.iter().find_map(|d| d.child(k));
        let mut letters = vec![];
        let mut pieces = vec![];
        let edit = self.m.edit;
        // What a line has for a word that has to be broken: the margins of the paragraph are not for it.
        let room = (width - length("marL").max(0.) - length("marR").max(0.)).max(1.);
        let mut logical = String::new();
        for (ri, r) in p.children.iter().enumerate() {
            let rpr = r.child("rPr");
            // What counts for the cursor, which is not always what is shown.
            let base = logical.len();
            if let Some(m) = ooxml::math_run::of_node(r) {
                if edit {
                    logical.push(ooxml::math_run::MARK);
                }
                // Its own font is always that of the equations, and they are drawn with the one there is.
                let missing = self.m.fonts.substituted.clone();
                let mut l = self.letter(ooxml::math_run::letters(m), h, &lvl, own_items, scale.0);
                self.m.fonts.substituted = missing;
                (l.run, l.computed) = (ri as u32, true);
                pieces.push(Piece::Equation(letters.len(), crate::equation::place(&crate::equation::read(m), l.size, l.color, base, self.m.fonts)));
                letters.push(l);
                continue;
            }
            let original = match &*r.name {
                "r" | "fld" => r.child("t").map_or("", |t| t.text.as_str()),
                "br" => "\n",
                _ => "",
            };
            if edit {
                logical.push_str(original);
            }
            let mut t = match &*r.name {
                "r" => r.child("t").map_or(String::new(), |t| t.text.clone()),
                "fld" if r.attr("type") == Some("slidenum") => {
                    self.m.says.number = true;
                    self.number.to_string()
                }
                "fld" if r.attr("type") == Some("slidecount") => {
                    self.m.says.total = true;
                    self.m.total.to_string()
                }
                "fld" if r.attr("type").is_some_and(crate::names::is_name) => {
                    let shown = self.m.name_field(r.attr("type").unwrap_or_default(), self.number);
                    shown.unwrap_or_else(|| original.to_string())
                }
                // Automatic dates show today's, as when the presentation is shown.
                "fld" if r.attr("type").is_some_and(|t| t.starts_with("datetime")) => {
                    let language = rpr.into_iter().chain(lvl.iter().filter_map(|n| n.child("defRPr"))).find_map(|r| r.attr("lang"));
                    r.attr("type").and_then(|t| crate::dates::shown(t, language)).unwrap_or_default()
                }
                "fld" => r.child("t").map_or(String::new(), |t| t.text.clone()),
                "br" => {
                    pieces.push(Piece::Break);
                    continue;
                }
                _ => {
                    // What is not known: at least its text.
                    let mut s = String::new();
                    if !matches!(&*r.name, "pPr" | "endParaRPr") {
                        r.walk(&mut |x| if x.is("t") { s.push_str(&x.text) });
                    }
                    s
                }
            };
            if t.is_empty() {
                continue;
            }
            let mut l = self.letter(rpr, h, &lvl, own_items, scale.0);
            l.run = ri as u32;
            l.computed = r.is("fld");
            // How many are drawn for each letter: `ß` in capitals is two.
            let many: Vec<usize> = if edit && l.caps > 0 { t.chars().map(|c| c.to_uppercase().count()).collect() } else { vec![] };
            // Which letters are drawn as small capitals.
            let mut low: Vec<bool> = vec![];
            if l.caps == 2 {
                low = t.chars().flat_map(|c| c.to_uppercase().map(move |_| c.is_lowercase())).collect();
            }
            if l.caps > 0 {
                t = t.to_uppercase();
            }
            t = t.chars().map(document::symbol).collect();
            let small = (l.caps == 2).then(|| Char { size: l.size * SMALL, small: true, ..l.clone() });
            let k = letters.len();
            // Byte of the original for each letter drawn: its length may change.
            let each = original.char_indices().enumerate().flat_map(|(n, (b, _))| std::iter::repeat_n(b, many.get(n).copied().unwrap_or(1)));
            let offs: Vec<usize> = if edit { each.chain([original.len()]).collect() } else { vec![] };
            let en = |c: usize| base + offs.get(c).or(offs.last()).copied().unwrap_or(0);
            let mut c = 0;
            for (i, q) in t.split('\t').enumerate() {
                if i > 0 {
                    pieces.push(Piece::Tab(k));
                    c += 1;
                }
                for (j, q) in q.split(['\n', '\u{b}']).enumerate() {
                    if j > 0 {
                        pieces.push(Piece::Break);
                        c += 1;
                    }
                    let n0 = pieces.len();
                    match &small {
                        None => chop(q, k, &l, room, &mut self.m.fonts, &mut pieces),
                        Some(s) => {
                            // Stretches of the same size.
                            let is_low = |n: usize| low.get(c + n).copied().unwrap_or(false);
                            let (mut a, mut now) = (0, is_low(0));
                            for (n, (b, _)) in q.char_indices().enumerate().chain([(usize::MAX, (q.len(), ' '))]) {
                                if b == q.len() || is_low(n) != now {
                                    if a < b {
                                        let (k, l) = if now { (k + 1, s) } else { (k, &l) };
                                        chop(&q[a..b], k, l, room, &mut self.m.fonts, &mut pieces);
                                    }
                                    (a, now) = (b, !now);
                                }
                            }
                        }
                    }
                    if edit {
                        for x in &mut pieces[n0..] {
                            if let Piece::Word { text, begin, end, .. } = x {
                                let n = text.chars().count();
                                (*begin, *end) = (en(c), en(c + n));
                                c += n;
                            }
                        }
                    } else {
                        c += q.chars().count();
                    }
                }
            }
            letters.push(l);
            letters.extend(small);
        }
        let final_ = self.letter(p.child("endParaRPr").filter(|_| letters.is_empty()), h, &lvl, own_items, scale.0);
        let (left, indent) = (length("marL"), length("indent"));
        let right = length("marR").max(0.);
        // Bullet: the first layer that says something wins.
        let bullet = all_items.iter().find_map(|d| d.children.iter().find(|x| matches!(&*x.name, "buNone" | "buChar" | "buAutoNum" | "buBlip")));
        let bullet_node = bullet;
        let with_text = pieces.iter().any(|p| matches!(p, Piece::Word { .. } | Piece::Equation(..)));
        let bullet_kind = match bullet.map(|v| &*v.name) {
            Some("buAutoNum") => 2,
            Some("buChar" | "buBlip") => 1,
            _ => 0,
        };
        // The first that says it, as with the colour: `buFontTx` is that of the text.
        let own_font = all_items.iter().find_map(|d| d.children.iter().find(|x| x.name.starts_with("buFont"))).filter(|f| f.is("buFont")).and_then(|f| f.attr("typeface"));
        let mut text = None;
        match bullet.map(|v| (&*v.name, v)) {
            Some(("buAutoNum", v)) if with_text => {
                let begin = v.num::<i64>("startAt").unwrap_or(1);
                counts[n] = if counts[n] == 0 { begin } else { counts[n].saturating_add(1) };
                text = Some(numeral(counts[n], v.attr("type").unwrap_or("")));
            }
            Some((k, v)) => {
                if with_text {
                    counts[n] = 0;
                }
                if with_text && k != "buNone" {
                    let c = v.attr("char").unwrap_or("•");
                    text = Some(shown_sign(c, own_font));
                }
            }
            None => {}
        }
        if with_text {
            counts[n + 1..].fill(0);
        }
        let rtl = crate::is_true(all_items.iter().find_map(|d| d.attr("rtl")));
        // The first that says it: `buClrTx` is that of the text, whatever its style has.
        let own_color = all_items.iter().find_map(|d| d.children.iter().find(|x| x.name.starts_with("buClr"))).filter(|c| c.is("buClr")).and_then(|c| self.theme.color_dml(c));
        let own_size = all_items.iter().find_map(|d| d.children.iter().find(|x| x.name.starts_with("buSz")));
        let bullet = text.map(|t| {
            let mut l = letters.first().unwrap_or(&final_).clone();
            // Of a text that begins with a link, that of its letters without it.
            if let Some(r) = p.children.get(l.run as usize).and_then(|r| r.child("rPr")).filter(|_| l.link.is_some()) {
                let mut plain = r.clone();
                plain.children.retain(|c| !c.is("hlinkClick"));
                let c = self.letter(Some(&plain), h, &lvl, own_items, scale.0);
                (l.color, l.kept) = (c.color, c.kept);
            }
            (l.underline, l.strike, l.link, l.background, l.rise) = (None, 0, None, None, 0.);
            if let Some(c) = own_color {
                l.color = c;
                l.kept.opacity = 100;
            }
            match own_size {
                Some(s) if s.is("buSzPct") => l.size *= s.attr("val").and_then(percent).unwrap_or(1.),
                Some(s) if s.is("buSzPts") => l.size = s.num::<f32>("val").map_or(l.size, |v| (v / 100.).clamp(1., 400.) * scale.0),
                _ => {}
            }
            // The bullet of an ordinary font is drawn with it: Carlito's is huge.
            if let Some(n) = own_font.filter(|n| !n.starts_with('+') && !n.contains("dings") && *n != "Symbol") {
                l.face = self.m.face(n, false, false);
            }
            // «1.» has its full stop on the left if it goes from right to left.
            let f = self.m.fonts.shape_line(&l.face, &t, Some(rtl));
            (l, f)
        });
        let picture = bullet.as_ref().zip(bullet_node.filter(|b| b.is("buBlip"))).and_then(|((l, _), b)| {
            // Inherited, the part of its picture; its own, the relationship of this slide.
            let data = if b.text.is_empty() { self.m.image(&self.rels.clone(), b.child("blip")?.rel("embed")?) } else { self.m.image_part(&b.text) }?;
            let (w, h, _) = render::canvas::image_size(&data)?;
            let high = l.size * 0.7;
            Some((data, high * (w as f32 / h.max(1) as f32).clamp(0.05, 20.), high))
        });
        let spacing = |k: &str, m: &Self| {
            let _ = m;
            match child(k).and_then(ratio) {
                Some(Ok(p)) => p * letters.first().unwrap_or(&final_).size * 1.2,
                Some(Err(v)) => v,
                None => 0.,
            }
        };
        let gap = if self.m.finds_size { 1. - scale.1 } else { scale.0 };
        let (before, after) = (spacing("spcBef", self) * gap, spacing("spcAft", self) * gap);
        let inter = match child("lnSpc").and_then(ratio).unwrap_or(Ok(1.)) {
            Ok(p) => Ok((p - scale.1).max(0.1)),
            x => x,
        };
        let own = all_items.iter().find(|d| d.child("lnSpc").is_some()).and_then(|d| OdfLines::read(d));
        let inter = if own.is_some() { Ok((1. - scale.1).max(0.1)) } else { inter };
        // Where each stops, and which part of the text up to the next one goes before it.
        let tabs: Vec<(f32, f32)> = child("tabLst").map(|t| t.all_items("tab").map(|t| (emu(t, "pos"), match t.attr("algn") { Some("dec") => DECIMAL, Some("r") => 1., Some("ctr") => 0.5, _ => 0. })).collect()).unwrap_or_default();
        let signs = if tabs.is_empty() { vec![] } else { all_items.iter().find(|d| d.child("tabLst").is_some()).map(|d| leaders::of(d)).unwrap_or_default() };
        let tab = Some(length("defTabSz")).filter(|t| *t > 1.).unwrap_or(72.);
        let own_align = crate::equation::alignment(p);
        let align = own_align.unwrap_or_else(|| match all_items.iter().find_map(|d| d.attr("algn")) {
            Some("ctr") => 1,
            Some("r") => 2,
            Some("just" | "dist") => 3,
            _ => 0,
        });
        let info = edit.then(|| {
            let space = |k: &str, d: f32| match child(k).and_then(ratio) {
                Some(Ok(p)) => Spacing::Lines(p),
                Some(Err(v)) => Spacing::Points(v),
                None => Spacing::Lines(d),
            };
            let size = letters.first().unwrap_or(&final_).size.max(0.1);
            let sign_size = match own_size {
                Some(s) if s.is("buSzPct") => s.attr("val").and_then(percent).unwrap_or(1.),
                Some(s) if s.is("buSzPts") => s.num::<f32>("val").map_or(1., |v| (v / 100.).clamp(1., 400.) * scale.0 / size),
                _ => 1.,
            };
            let stops = child("tabLst").map(|t| t.all_items("tab").map(|t| (emu(t, "pos"), crate::text_edit::STOP_KINDS.iter().position(|k| t.attr("algn") == Some(k)).unwrap_or(0) as u8)).collect()).unwrap_or_default();
            let sign = match bullet_node {
                Some(b) if bullet_kind == 2 => b.attr("type").unwrap_or("arabicPeriod").to_string(),
                Some(b) => b.attr("char").map_or(String::new(), |c| shown_sign(c, child("buFont").and_then(|f| f.attr("typeface")))),
                None => String::new(),
            };
            let start = bullet_node.and_then(|b| b.num::<u32>("startAt")).unwrap_or(1);
            ParaInfo { align, rtl, level: n, bullet: bullet_kind, letter: letters.first().unwrap_or(&final_).info(), line: space("lnSpc", 1.), before: space("spcBef", 0.), after: space("spcAft", 0.), left, indent, sign, start, sign_color: own_color, sign_size, right, tabs: stops }
        });
        let bidi = rtl || pieces.iter().any(|p| matches!(p, Piece::Word { text, .. } if render::bidi::has_rtl(text)));
        let mut q = Paragraph { letters, pieces, lines: vec![], bullet, picture, left, right: if rtl { 0. } else { right }, indent, before, after, align, inter, adds: matches!(own, Some(OdfLines::Added(_))), para: 0, logical, info, is_blank: None, rtl, bidi, levels: Default::default(), leaders: vec![] };
        if bidi {
            q.levels = q.directions();
        }
        // How far into each word its decimal separator is, if there is any stop for that.
        let mut points = vec![];
        if tabs.iter().any(|t| t.1 == DECIMAL) {
            let language = p.children.iter().filter_map(|r| r.child("rPr")).chain(lvl.iter().filter_map(|n| n.child("defRPr"))).find_map(|r| r.attr("lang"));
            let separator = ooxml::word_fields::decimal_of(language.unwrap_or_default());
            for x in &q.pieces {
                points.push(match x {
                    Piece::Word { letter, text, .. } => text.split_once(separator).map(|(whole, _)| measured(&q.letters[*letter], whole, &mut self.m.fonts)),
                    _ => None,
                });
            }
        }
        q.distribute((width - q.right).max(1.), (&tabs, tab), &points, &signs);
        let (as_it_is, even) = (self.m.font_lines, self.m.even_lines);
        for l in &mut q.lines {
            let mut measure = |x: &Char| {
                let (up, down) = if even { EVEN } else { x.face.line(as_it_is) };
                l.asc = l.asc.max(up * x.size + x.rise.max(0.));
                l.desc = l.desc.max(down * x.size - x.rise.min(0.));
            };
            let (mut any, mut equations) = (false, false);
            for (_, i, _) in &l.pieces {
                match &q.pieces[*i] {
                    Piece::Word { letter, .. } => {
                        measure(&q.letters[*letter]);
                        any = true;
                    }
                    Piece::Equation(..) => equations = true,
                    _ => {}
                }
            }
            if !any && !equations {
                measure(q.letters.first().unwrap_or(&final_));
            }
            for (_, i, _) in l.pieces.iter().filter(|_| equations) {
                if let Piece::Equation(letter, e) = &q.pieces[*i] {
                    let (up, down) = e.height(q.letters[*letter].size);
                    (l.asc, l.desc) = (l.asc.max(up), l.desc.max(down));
                }
            }
            l.over = match own {
                Some(OdfLines::Added(v)) => v,
                Some(OdfLines::Least(v)) => (v - l.asc - l.desc).max(0.),
                None => 0.,
            };
        }
        if edit && q.letters.is_empty() {
            q.is_blank = Some(final_);
        }
        q
    }

    /// The text of a fontwork shape, line by line, without wrapping: each piece shaped, with its
    /// size, colour and where it comes from (paragraph and run), and the alignment of the first
    /// paragraph (0 left, 0.5 centre, 1 right).
    pub(crate) fn fontwork_lines(&mut self, tx: &Node, h: &Inheritance) -> (Vec<Vec<crate::fontwork::Piece>>, f32) {
        let mut counts = [0; 9];
        let mut o: Vec<Vec<crate::fontwork::Piece>> = vec![];
        let mut align = None;
        let mut chars = 0;
        for (k, p) in tx.all_items("p").enumerate().take(render::fontwork::MAX_LINES) {
            let q = self.paragraph(p, h, &mut counts, fit_scale(&h.bodies).0, 1e6);
            align.get_or_insert(match q.align {
                0 => 0.,
                2 => 1.,
                _ => 0.5,
            });
            let mut line = vec![];
            for x in &q.pieces {
                match x {
                    Piece::Word { letter, text, .. } if chars < render::fontwork::MAX_CHARS => {
                        chars += text.len();
                        let l = &q.letters[*letter];
                        let shape = self.m.fonts.shape_text(&l.face, text);
                        line.push(crate::fontwork::Piece { shape, size: l.size, color: l.color, para: k, run: l.run });
                    }
                    Piece::Equation(letter, e) if chars < render::fontwork::MAX_CHARS => {
                        chars += e.said.len();
                        let l = &q.letters[*letter];
                        let shape = self.m.fonts.shape_text(&l.face, &e.said);
                        line.push(crate::fontwork::Piece { shape, size: l.size, color: l.color, para: k, run: l.run });
                    }
                    Piece::Tab(_) => {
                        if let Some(l) = q.letters.first() {
                            let shape = self.m.fonts.shape_text(&l.face, " ");
                            line.push(crate::fontwork::Piece { shape, size: l.size, color: l.color, para: k, run: l.run });
                        }
                    }
                    Piece::Break => o.push(std::mem::take(&mut line)),
                    _ => {}
                }
            }
            o.push(line);
        }
        (o, align.unwrap_or(0.5))
    }

    /// Places the text in its box. Returns the height it takes: when it stands up, what its lines take across.
    pub(crate) fn text(&mut self, tx: &Node, h: &Inheritance, bbox: [f32; 4], o: &mut Batch, paints: bool) -> f32 {
        let block = self.m.block.take();
        let body = |k: &str| h.bodies.iter().find_map(|c| c.attr(k));
        let margin = |k: &str, d: f32| h.bodies.iter().find(|c| c.attr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(-500., 500.);
        if let Some(rtl) = body("vert").and_then(|v| ["wordArtVert", "wordArtVertRtl"].iter().position(|k| *k == v)) {
            if paints {
                let (l, t) = (margin("lIns", 7.2), margin("tIns", 3.6));
                let (w, a) = ((bbox[2] - l - margin("rIns", 7.2)).max(1.), (bbox[3] - t - margin("bIns", 3.6)).max(1.));
                let anchor = match body("anchor") {
                    Some("ctr") => 0.5,
                    Some("b") => 1.,
                    _ => 0.,
                };
                self.m.text_scale = fit_scale(&h.bodies).0;
                let mut d = Batch::default();
                self.stacked(tx, h, [bbox[0] + l, bbox[1] + t, w, a], anchor, rtl == 1, &mut d);
                let turn = body("rot").and_then(|r| r.parse::<f32>().ok()).filter(|r| r.is_finite()).map_or(0., |r| r / 60_000. % 360.) + if h.over { 180. } else { 0. };
                if turn != 0. {
                    d.rotate(bbox[0] + bbox[2] / 2., bbox[1] + bbox[3] / 2., turn);
                }
                o.put(d);
            }
            // The text does not say how high the box is.
            return if paints { bbox[3] } else { 0. };
        }
        let rotation = standing(body("vert"));
        let [x, y, w, a] = bbox;
        let (cx, cy) = (x + w / 2., y + a / 2.);
        let (x, y, w, a) = if rotation == 0. { (x, y, w, a) } else { (cx - a / 2., cy - w / 2., a, w) };
        let (ml, mt, mr, mb) = (margin("lIns", 7.2), margin("tIns", 3.6), margin("rIns", 7.2), margin("bIns", 3.6));
        // When rotated, the margins are still those of the page.
        let (ml, mt, mr, mb) = if rotation == 90. { (mt, mr, mb, ml) } else if rotation == -90. { (mb, ml, mt, mr) } else { (ml, mt, mr, mb) };
        let free = body("wrap") == Some("none");
        let (w, a) = (w - ml - mr, a - mt - mb);
        // Margins wider than the box move the middle of a text that does not need its width.
        let narrow = if free { (w - 1.).min(0.) / 2. } else { 0. };
        let x = x + ml + narrow;
        // Nor do they push it: the box of a horizontal line, that has no height, is turned over.
        let short = match body("anchor") {
            Some("ctr") => 0.5,
            Some("b") => 0.,
            _ => 1.,
        };
        let y = y + mt + if free { a.min(0.) * short } else { 0. };
        let (w, a) = (w.max(1.), a.max(0.));
        let (mut scale, search) = fit_scale(&h.bodies);
        let cols = body("numCol").and_then(|c| c.parse::<usize>().ok()).unwrap_or(1).clamp(1, 16);
        let stub = if cols > 1 { margin("spcCol", 0.).max(0.) } else { 0. };
        let wc = ((w - stub * (cols - 1) as f32) / cols as f32).max(1.);
        let height_of = |p: &Paragraph, l: &Line| match p.inter {
            Ok(k) => (l.asc + l.desc) * k + l.over,
            Err(v) => v,
        };
        let mut sizes = SCALES[1..].iter();
        self.m.finds_size = search;
        let letters = self.m.letters;
        let (mut ps, rows, total) = loop {
            let mut counts = [0; 9];
            let mut ps: Vec<Paragraph> = vec![];
            for (k, p) in tx.all_items("p").enumerate() {
                if self.m.letters == 0 {
                    break;
                }
                let mut q = self.paragraph(p, h, &mut counts, scale, if free { 1e5 } else { wc });
                q.para = k;
                // Nothing is added over the first line of all.
                // Nor over the first of a paragraph where spaces are added up; elsewhere it is one of them (`gap`).
                if let Some(l) = q.lines.first_mut().filter(|_| (k == 0 || !self.m.greatest_gap) && q.adds) {
                    l.over = 0.;
                }
                self.m.letters = self.m.letters.saturating_sub(1 + q.pieces.len());
                ps.push(q);
            }
            // Line by line: height and what comes before.
            let mut total = 0.;
            let mut rows: Vec<(usize, usize, f32, f32)> = vec![];
            for (i, p) in ps.iter().enumerate() {
                for (j, l) in p.lines.iter().enumerate() {
                    let before = if j == 0 && i > 0 { self.m.gap(&ps[i - 1], p) } else { 0. };
                    let al = height_of(p, l);
                    rows.push((i, j, before, al));
                    total += before + al;
                }
            }
            // In columns, what counts is how high the columns have to be.
            let total = if cols > 1 { column_height(&rows, cols, total) } else { total };
            if !search || total <= a + 0.5 {
                break (ps, rows, total);
            }
            let Some(next) = sizes.next() else { break (ps, rows, total) };
            (scale, self.m.letters) = (*next, letters);
        };
        (self.m.text_scale, self.m.finds_size) = (scale, false);
        if !paints {
            return total + mt + mb;
        }
        let anchor = match body("anchor") {
            Some("ctr") => 0.5,
            Some("b") => 1.,
            _ => 0.,
        };
        // Without wrapping, LibreOffice does not measure the first line of a paragraph as it is: it takes
        // its indent out once more (a hanging one makes it wider), unless it goes further in than the margin.
        // Its margin on the right counts too.
        // Measured with margins and indents of both signs; what counts is that the block falls where there.
        let extra = |p: &Paragraph, j: usize| match (free, j == 0 && p.bullet.is_none()) {
            (false, _) => p.left,
            (true, true) if p.indent > p.left + 0.01 => -p.indent,
            (true, true) => -2. * p.indent,
            (true, false) => 0.,
        };
        let more = ps.iter().flat_map(|p| p.lines.iter().enumerate().map(|(j, l)| l.width + extra(p, j) + if free { p.right } else { 0. })).fold(0f32, f32::max);
        // Centred in its box even if the text is not: all together, as wide as its longest line.
        let side = if is_true(body("anchorCtr")) && (more < w || free) { (w - more) / 2. } else { 0. };
        // One that is not centred keeps its margin, also in the box of a vertical line, that has no width.
        let kept = if is_true(body("anchorCtr")) { 0. } else { narrow };
        // Or all together on the side that LibreOffice says, while the text is as it was.
        let block = block.filter(|b| free && rotation == 0. && cols == 1 && ps.first().is_some_and(|p| b.is_for(p.align, is_true(body("anchorCtr"))))).and_then(|b| b.place(w, more));
        let mut d = Batch::default();
        d.pars.extend(ps.iter_mut().filter_map(|p| p.info.take()));
        // What does not fit goes out by the other side of where it is anchored.
        let y0 = y + if cols == 1 { (a - total) * anchor } else { 0. };
        let (mut yy, mut col) = (y0, 0);
        // Where the paragraph being drawn started: its first order and its top.
        let mut began = (0usize, y0);
        for (k, (i, j, before, al)) in rows.into_iter().enumerate() {
            yy += before;
            if cols > 1 && col + 1 < cols && yy + al > y + a + 0.5 {
                col += 1;
                yy = y;
            }
            let (p, l) = (&ps[i], &line_para(&ps, i, j));
            // Each line is placed below in the whole width: already centred, or at the other end.
            let dx = match (p.align, block) {
                (1, Some(b)) => b + (more - w) / 2.,
                (2, Some(b)) => b + more - w,
                (_, Some(b)) => b,
                (1, _) => 0.,
                (2, _) => kept - side,
                _ => side - kept,
            };
            let xc = x + dx + (wc + stub) * col as f32;
            if j == 0 {
                began = (d.cmds.len(), yy);
            }
            p.paint(l, (j == 0, k, self.m.edit, self.m.layers.no_marks), xc, wc, yy, al, &mut self.m.fonts, &mut d);
            if j + 1 == p.lines.len() {
                if let Some(t) = d.texts.last_mut() {
                    t.following = After::Paragraph;
                }
                d.para_marks.push((p.para as u32, (began.0, d.cmds.len()), [xc, began.1, wc, (yy + al - began.1).max(0.)]));
            }
            yy += al;
        }
        // Besides, the text may have a turn of its own inside the shape.
        let turn = own_turn(&h.bodies) + if h.over { 180. } else { 0. };
        if turn != 0. {
            d.rotate(cx, cy, turn);
        }
        o.put(d);
        total + mt + mb
    }
}
/// The least height with which some lines fit in columns: for each one, its paragraph, its place in it,
/// what goes before and its height. A column is filled before going on to the next one.
fn column_height(rows: &[(usize, usize, f32, f32)], cols: usize, total: f32) -> f32 {
    let fits = |high: f32| {
        let (mut col, mut y) = (0, 0.);
        rows.iter().all(|(.., before, al)| {
            y += before;
            if col + 1 < cols && y + al > high + 0.5 {
                (col, y) = (col + 1, 0.);
            }
            y += al;
            y <= high + 0.5
        })
    };
    let (mut short, mut enough) = (total / cols as f32 * 0.9, total);
    if !enough.is_finite() {
        return total;
    }
    // Of something huge, the halves may stop getting closer.
    for _ in 0..40 {
        if enough - short <= 0.25 {
            break;
        }
        let k = (short + enough) / 2.;
        if fits(k) { enough = k } else { short = k }
    }
    enough
}
/// Where LibreOffice puts the whole of a text that does not wrap, which goes along with its shape as it was in ODF
/// (`odf::slides::frame`): the alignment of its paragraphs is then inside the width of the longest line.
#[derive(Clone, Copy)]
pub(crate) struct Block {
    /// The alignment of its first paragraph, and whether it was centered whole.
    was: (u8, bool),
    side: Side,
}
#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
    /// None of them, but when it is wider than the shape: how much of what goes out does it by the left.
    Wider(f32),
}
impl Block {
    pub(crate) fn of(s: &Node) -> Option<Block> {
        let mut parts = crate::layers::odf_ext(s)?.attr("frame")?.split(';');
        let state = parts.next()?.as_bytes();
        let side = parts.find_map(|p| match p {
            "draw:textarea-horizontal-align=left" => Some(Side::Left),
            "draw:textarea-horizontal-align=right" => Some(Side::Right),
            "fo:text-align=start" => Some(Side::Wider(0.)),
            "fo:text-align=center" => Some(Side::Wider(0.5)),
            "fo:text-align=right" => Some(Side::Wider(1.)),
            _ => None,
        })?;
        Some(Block { was: (b"lcrj".iter().position(|k| Some(k) == state.get(2))? as u8, state.get(3) == Some(&b'1')), side })
    }
    fn is_for(self, align: u8, centered: bool) -> bool {
        self.was == (align, centered)
    }
    /// How far from the left of a box of width `w` begins a text of width `text`.
    fn place(self, w: f32, text: f32) -> Option<f32> {
        match self.side {
            Side::Left => Some(0.),
            Side::Right => Some(w - text),
            Side::Wider(k) => (text > w).then_some((w - text) * k),
        }
    }
}
fn start_x(l: &Line) -> f32 {
    l.pieces.first().map_or(0., |q| q.0)
}
fn line_para(v: &[Paragraph], i: usize, j: usize) -> &Line {
    &v[i].lines[j]
}
fn percent_sign(s: &str) -> Option<f32> {
    match s.strip_prefix('-') {
        Some(s) => percent(s).map(|v| -v),
        None => percent(s),
    }
}

/// A stop where numbers have their decimal separator, among those with the part of the text before them.
const DECIMAL: f32 = 2.;

fn measured(l: &Char, t: &str, f: &mut Fonts) -> f32 {
    f.width(&l.face, t) * l.size * l.kept.wide + if l.spacing == 0. { 0. } else { l.spacing * f.shape_text(&l.face, t).glyphs.len() as f32 }
}
fn chop(s: &str, k: usize, l: &Char, width: f32, f: &mut Fonts, o: &mut Vec<Piece>) {
    let measure = |f: &mut Fonts, t: &str| measured(l, t, f);
    let piece = |f: &mut Fonts, t: &str, short: bool| {
        let a = measure(f, t);
        let u = t.trim_end_matches(' ');
        let useful = if u.len() < t.len() { measure(f, u) } else { a };
        Piece::Word { letter: k, text: t.into(), useful, width: a, short, begin: 0, end: 0 }
    };
    // One that fills its box is not broken for a rounding, as in a line, nor because it is written with
    // a font in the place of another a little narrower.
    let fits = width + 0.1 + if l.face.unknown { width.max(0.) * 0.15 } else { 0. };
    let oriental = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF);
    for word in s.split_inclusive([' ', '-', '\u{200b}']) {
        let short = word.ends_with([' ', '-', '\u{200b}']);
        let endless = word.len() > 2000;
        if !endless {
            // Nearly all fit.
            let p = piece(f, word, short);
            if matches!(p, Piece::Word { useful, .. } if useful <= fits) && (word.is_ascii() || !word.chars().any(oriental)) {
                o.push(p);
                continue;
            }
        }
        // Longer than a line, or written without spaces: broken by letters.
        let long = endless || measure(f, word.trim_end()) > fits;
        let mut begin = 0;
        // What it takes up to here.
        let mut acc = 0.;
        for (i, c) in word.char_indices() {
            let takes = if long && c != ' ' { f.width(&l.face, c.encode_utf8(&mut [0; 4])) * l.size * l.kept.wide + l.spacing } else { 0. };
            // What takes no space goes with its letter, but thousands of accents in a row are broken too.
            if i > begin && (oriental(c) || long && (takes > 0. && acc + takes > width || i - begin > 2000)) {
                o.push(piece(f, &word[begin..i], true));
                (begin, acc) = (i, 0.);
            }
            acc += takes;
        }
        o.push(piece(f, &word[begin..], short));
    }
}

impl Piece {
    /// How wide it is without its trailing spaces, and with them.
    fn widths(&self) -> (f32, f32) {
        match self {
            Piece::Word { useful, width, .. } => (*useful, *width),
            Piece::Equation(_, e) => (e.drawn.width, e.drawn.width),
            Piece::Tab(_) | Piece::Break => (0., 0.),
        }
    }
}
impl Paragraph {
    fn distribute(&mut self, width: f32, (tabs, tab): (&[(f32, f32)], f32), points: &[Option<f32>], signs: &[Option<char>]) {
        let v = self.bullet.as_ref().map_or(0., |(l, f)| self.picture.as_ref().map_or(f.width * l.size + l.size * 0.25, |p| p.1));
        // With a bullet the text starts at the margin; if it does not fit, after the bullet.
        let first_line = if self.bullet.is_some() { (self.left + self.indent + v).max(if self.indent < 0. { self.left } else { 0. }) } else { self.left + self.indent };
        let mut l = Line::default();
        let mut x = first_line.max(0.);
        let left = self.left.max(0.);
        let mut is_blank = true;
        for (i, p) in self.pieces.iter().enumerate() {
            match p {
                Piece::Break => {
                    (l.width, l.end) = (x - left, true);
                    self.lines.push(std::mem::take(&mut l));
                    (x, is_blank) = (left, true);
                }
                Piece::Tab(_) => {
                    let at = tabs.iter().position(|t| t.0 > x + 0.5);
                    let (stop, before) = at.map_or((((x + 0.5) / tab).floor() * tab + tab, 0.), |k| tabs[k]);
                    if let Some(sign) = at.and_then(|k| *signs.get(k)?) {
                        self.leaders.push((i, sign));
                    }
                    let mut a = stop;
                    if before > 0. {
                        let (mut all, mut text) = (0., 0.);
                        for (k, p) in self.pieces.iter().enumerate().skip(i + 1) {
                            if !matches!(p, Piece::Word { .. } | Piece::Equation(..)) {
                                break;
                            }
                            let (useful, width) = p.widths();
                            // What goes after the separator is on the other side of the stop.
                            if let Some(whole) = points.get(k).copied().flatten().filter(|_| before == DECIMAL) {
                                text = all + whole;
                                break;
                            }
                            (text, all) = (all + useful, all + width);
                        }
                        a = (stop - text * before.min(1.)).max(x);
                    }
                    l.pieces.push((x, i, a - x));
                    x = a;
                }
                Piece::Word { .. } | Piece::Equation(..) => {
                    let (useful, w) = p.widths();
                    if x + useful > width + 0.1 && !is_blank {
                        // Go back from the last place where it can be broken.
                        let cut = l.pieces.iter().rposition(|q| matches!(self.pieces[q.1], Piece::Word { short: true, .. } | Piece::Equation(..) | Piece::Tab(_)));
                        let queue = cut.map_or(vec![], |c| l.pieces.split_off(c + 1));
                        self.lines.push(std::mem::take(&mut l));
                        x = left;
                        for (_, j, w) in queue {
                            l.pieces.push((x, j, w));
                            x += w;
                        }
                    }
                    l.pieces.push((x, i, w));
                    x += w;
                    is_blank = false;
                }
            }
        }
        l.end = true;
        self.lines.push(l);
        for l in &mut self.lines {
            l.width = l.pieces.last().map_or(0., |q| q.0 + match &self.pieces[q.1] {
                Piece::Tab(_) | Piece::Break => q.2,
                p => p.widths().0,
            });
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn paint(&self, l: &Line, (first_line, nl, edit, no_marks): (bool, usize, bool, bool), x: f32, w: f32, y: f32, al: f32, f: &mut Fonts, o: &mut Batch) {
        let base = y + al - l.desc * self.inter.map_or(1., |k| if k < 1. { k } else { 1. });
        let begin = l.pieces.first().map_or(0., |q| q.0);
        let w = w - self.right;
        let excess = w - l.width;
        // `algn` says the side that is seen; here it counts from where the paragraph starts.
        let align = if self.rtl && self.align % 2 == 0 { 2 - self.align } else { self.align };
        let dx = x + match align {
            // Centred counts the left margin.
            1 => excess / 2.,
            2 => excess,
            _ => 0.,
        } * if self.rtl { -1. } else { 1. };
        let gaps = l.pieces.iter().rev().skip(1).filter(|q| matches!(&self.pieces[q.1], Piece::Word { text, .. } if text.ends_with(' '))).count();
        let stretch = if self.align == 3 && !l.end && gaps > 0 && excess > 0. { excess / gaps as f32 } else { 0. };
        let visual = self.bidi.then(|| self.visual(l, w, stretch, f)).unwrap_or_default();
        let count = if self.bidi { visual.len() } else { l.pieces.len() };
        if let (true, Some((data, wide, high))) = (first_line, &self.picture) {
            let at = (self.left + self.indent).max(0.).min(begin);
            let middle = base - (l.asc - l.desc) / 2.;
            o.cmds.push(Command::Image { x: dx + if self.rtl { w - at - wide } else { at }, y: middle - high / 2., w: *wide, h: *high, data: data.clone(), clip: [0.; 4] });
        } else if let (true, Some((b, shape))) = (first_line, &self.bullet) {
            let at = (self.left + self.indent).max(0.).min(begin);
            let bx = dx + if self.rtl { w - at - shape.width * b.size } else { at };
            o.cmds.push(Command::Text { x: bx, y: base, size: b.size, color: b.color, shape: shape.clone(), rotation: 0. });
            // Copied with the text, but without getting in the way when searching.
            o.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x: bx, y, w: shape.width * b.size, h: al, size: b.size, shape: shape.clone(), following: After::Tab, source: Default::default() });
        }
        if edit && !l.pieces.iter().any(|q| matches!(self.pieces[q.1], Piece::Word { .. } | Piece::Equation(..))) {
            // Empty line: the cursor must be able to be here too.
            let e = self.letters.first().or(self.is_blank.as_ref());
            let (size, info) = e.map_or((18., Default::default()), |e| (e.size, e.info()));
            let face = e.map_or_else(|| f.find("Carlito", false, false), |e| e.face.clone());
            let ends = |p: &Piece| match p {
                Piece::Word { end, .. } => Some(*end),
                Piece::Equation(_, e) => Some(e.end),
                _ => None,
            };
            let begin = self.pieces.iter().filter_map(ends).next_back().unwrap_or(0);
            let begin = if l.end && begin == 0 { self.logical.len() } else { begin };
            let px = if l.pieces.is_empty() && align == 0 { (self.left + if first_line { self.indent } else { 0. }).max(0.) } else { start_x(l) };
            let px = dx + if self.rtl { w - px } else { px };
            o.checkpoints.push(Checkpoint { para: self.para, begin, end: begin, line: nl, x: px, y, h: al, size, shape: f.shape_text(&face, ""), log: String::new(), letter: info });
        }
        let mut more = 0.;
        let mut i = 0;
        while i < count {
            let seen = visual.get(i).copied();
            let (px, k, w0) = seen.map_or_else(|| l.pieces[i], |p| (p.x, p.k, p.w));
            i += 1;
            if let Piece::Equation(letter, q) = &self.pieces[k] {
                self.paint_equation(&self.letters[*letter], q, (dx + px + more, base), (y, al, nl), o, (edit, no_marks));
                continue;
            }
            let Piece::Word { letter, text, .. } = &self.pieces[k] else {
                if let Some(t) = o.texts.last_mut() {
                    t.following = After::Tab;
                }
                if let Piece::Tab(letter) = &self.pieces[k] {
                    self.paint_leader(k, *letter, (dx + px + more, w0, base), f, o);
                }
                continue;
            };
            let (mut t, mut an) = (text.clone(), w0);
            let Piece::Word { mut begin, mut end, .. } = self.pieces[k] else { continue };
            if let Some(p) = seen {
                t = text[p.part.0..p.part.1].to_string();
                // In capitals there may not be as many letters: then it is all one place.
                let whole = self.logical.get(begin..end).unwrap_or("");
                if text.chars().count() == whole.chars().count() {
                    let at = |b: usize| begin + whole.char_indices().nth(text[..b].chars().count()).map_or(whole.len(), |c| c.0);
                    (begin, end) = (at(p.part.0), at(p.part.1));
                }
            }
            // Consecutive text of the same run is drawn at once.
            while stretch == 0. && !self.bidi && i < l.pieces.len() {
                match &self.pieces[l.pieces[i].1] {
                    Piece::Word { letter: q, text, end: f2, .. } if q == letter => {
                        t.push_str(text);
                        an += l.pieces[i].2;
                        end = *f2;
                        i += 1;
                    }
                    _ => break,
                }
            }
            let e = &self.letters[*letter];
            let px = dx + px + more;
            if stretch > 0. && !self.bidi && t.ends_with(' ') {
                more += stretch;
            }
            let odd = seen.is_some_and(|p| p.level % 2 == 1);
            let shaped = if odd { f.shape_dir(&e.face, &t, true, true) } else { f.shape_text(&e.face, &t) };
            let shape = e.kept.dress(&shaped, e.spacing / e.size);
            let visible = if self.bidi {
                if t.ends_with(' ') { f.width(&e.face, t.trim_end_matches(' ')) * e.size * e.kept.wide } else { an }
            } else if i == l.pieces.len() { shape.x_of(t.trim_end_matches(' ').len()) * e.size } else { an };
            if let Some(c) = e.background {
                o.cmds.push(Command::Rect { x: px, y, w: an, h: al, color: c });
            }
            let yb = base - e.rise;
            o.cmds.push(Command::Text { x: px, y: yb, size: e.size, color: e.ink(), shape: shape.clone(), rotation: 0. });
            let first = o.cmds.len();
            let color = e.ink();
            let g = (e.size / 16.).max(0.5);
            // The space after a right-to-left word is on its left.
            let ux = if odd { px + an - visible } else { px };
            let line = |o: &mut Batch, y: f32, thickness: f32, color: Color, dash: Dash| o.cmds.push(Command::Line { x0: ux, y0: y, x1: ux + visible, y1: y, thickness, color, dash });
            let through = yb - e.size * 0.27;
            match e.strike {
                0 => {}
                1 => line(o, through, g, color, Dash::Solid),
                _ => {
                    line(o, through - g, g, color, Dash::Solid);
                    line(o, through + g, g, color, Dash::Solid);
                }
            }
            // The second of a double one goes away from the letters.
            let over = e.kept.over.map(|(u, c)| (u, yb - e.size * 0.84, c, -1.));
            for (u, y, c, away) in e.underline.map(|u| (u, base + e.size * 0.12, e.underline_color, 1.)).into_iter().chain(over) {
                let c = c.unwrap_or(color);
                match u {
                    Underline::Simple => line(o, y, g, c, Dash::Solid),
                    Underline::Double => {
                        line(o, y, g, c, Dash::Solid);
                        line(o, y + g * 2. * away, g, c, Dash::Solid);
                    }
                    Underline::Points => line(o, y, g, c, Dash::Points),
                    Underline::Dashed => line(o, y, g, c, Dash::Dashed),
                    Underline::Thick => line(o, y + g / 2. * away, g * 2., c, Dash::Solid),
                    // A piece out of its order has only one word.
                    Underline::Words if self.bidi => line(o, y, g, c, Dash::Solid),
                    Underline::Words => {
                        for (from, word) in layout::words(&t) {
                            let (a, b) = (shape.x_of(from) * e.size, shape.x_of(from + word.trim_end().len()) * e.size);
                            o.cmds.push(Command::Line { x0: px + a, y0: y, x1: px + b, y1: y, thickness: g, color: c, dash: Dash::Solid });
                        }
                    }
                    Underline::Wave => wave(&mut o.cmds, ux, y + g * away, visible, g, c),
                }
            }
            if e.kept.opacity < 100 {
                layout::faded(&mut o.cmds[first..], e.kept.opacity);
            }
            if let Some(u) = &e.link {
                o.links.push(PageLink { turn: 0., bbox: [px, y, an, al], target: u.clone() });
            }
            if edit {
                let log = self.logical.get(begin..end).unwrap_or("").to_string();
                o.checkpoints.push(Checkpoint { para: self.para, begin, end, line: nl, x: px, y, h: al, size: e.size, shape: shape.clone(), log, letter: e.info() });
            }
            o.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x: px, y, w: an, h: al, size: e.size, shape, following: After::Nothing, source: e.source() });
        }
    }
    /// An equation at a place of the base of its line, whose top, height and number are `line`.
    fn paint_equation(&self, l: &Char, q: &crate::equation::Placed, (x, base): (f32, f32), (y, h, line): (f32, f32, usize), o: &mut Batch, (edit, no_marks): (bool, bool)) {
        let w = q.drawn.width;
        o.cmds.extend(q.drawn.commands.iter().map(|c| {
            let mut c = c.clone();
            layout::translate(&mut c, x, base);
            c
        }));
        if let Some(u) = &l.link {
            o.links.push(PageLink { turn: 0., bbox: [x, y, w, h], target: u.clone() });
        }
        let shape = q.letter(&l.face, l.size);
        if edit {
            let shape = shape.clone();
            o.checkpoints.push(Checkpoint { para: self.para, begin: q.begin, end: q.end, line, x, y, h, size: l.size, shape, log: ooxml::math_run::MARK.into(), letter: l.info() });
        }
        // Its letters are not one after another: what is hidden is all of it, as in what is drawn with figures.
        let turn = if no_marks { layout::DRAWN } else { 0 };
        let source = layout::SourcePos { fixed: true, ..l.source() };
        o.texts.push(PageText { turn, angle: layout::Angle::NONE, x, y, w, h, size: l.size, shape, following: After::Nothing, source });
    }
    /// The text of some pieces, and where each one starts in it.
    fn text_of(&self, pieces: impl Iterator<Item = usize>) -> (String, Vec<usize>) {
        let (mut s, mut at) = (String::new(), vec![]);
        for k in pieces {
            at.push(s.len());
            s.push_str(match &self.pieces[k] {
                Piece::Word { text, .. } => text.as_str(),
                // An object, which goes the way of what is around it.
                Piece::Equation(..) => "\u{FFFC}",
                Piece::Tab(_) => "\t",
                Piece::Break => " ",
            });
        }
        (s, at)
    }
    fn directions(&self) -> (Vec<u8>, Vec<usize>) {
        let (s, at) = self.text_of(0..self.pieces.len());
        (render::bidi::levels(&s, Some(self.rtl)).1, at)
    }
    /// The pieces of a line in visual order (UAX #9), each with its place. `stretch` is what each
    /// space of a justified line gets.
    fn visual(&self, l: &Line, w: f32, stretch: f32, f: &mut Fonts) -> Vec<Seen> {
        let (s, at) = self.text_of(l.pieces.iter().map(|p| p.1));
        let base = self.rtl as u8;
        let mut levels: Vec<u8> = vec![base; s.len()];
        for (i, ((_, k, _), &from)) in l.pieces.iter().zip(&at).enumerate() {
            let first = self.levels.1.get(*k).copied().unwrap_or(0);
            let to = at.get(i + 1).copied().unwrap_or(s.len());
            if let Some(v) = self.levels.0.get(first..first + to - from) {
                levels[from..to].copy_from_slice(v);
            }
        }
        render::bidi::reset_trailing(&s, &mut levels, base);
        // Cut where the level changes: brackets are mirrored and numbers are not.
        let mut v: Vec<Seen> = Vec::with_capacity(l.pieces.len());
        for (i, (&(_, k, pw), &from)) in l.pieces.iter().zip(&at).enumerate() {
            let Piece::Word { text, letter, .. } = &self.pieces[k] else {
                v.push(Seen { x: 0., k, w: pw, more: 0., part: (0, 0), level: levels.get(from).copied().unwrap_or(base) });
                continue;
            };
            let runs = render::bidi::runs(text, &levels[from..from + text.len()]);
            let e = &self.letters[*letter];
            for &(a, b, level) in &runs {
                let w = if runs.len() == 1 { pw } else {
                    let shape = f.shape_dir(&e.face, &text[a..b], true, level % 2 == 1);
                    shape.width * e.size * e.kept.wide + if e.spacing == 0. { 0. } else { e.spacing * shape.glyphs.len() as f32 }
                };
                let more = if b == text.len() && text.ends_with(' ') && i + 1 < l.pieces.len() { stretch } else { 0. };
                v.push(Seen { x: 0., k, w, more, part: (a, b), level });
            }
        }
        // A right-to-left line ends at the right margin, as far from it as a left-to-right one
        // starts from the left; the space that ends it hangs on the other side.
        let mut x = if self.rtl { w - start_x(l) - v.iter().map(|p| p.w + p.more).sum::<f32>() } else { start_x(l) };
        let order = render::bidi::visual(&v.iter().map(|p| p.level).collect::<Vec<_>>());
        order
            .into_iter()
            .map(|i| {
                // The space of a word from right to left is on its left.
                let p = Seen { x: if v[i].level % 2 == 1 { x + v[i].more } else { x }, ..v[i] };
                x += p.w + p.more;
                p
            })
            .collect()
    }
}
/// A stretch of a piece of a line with right-to-left text, where it is seen.
#[derive(Clone, Copy)]
struct Seen {
    x: f32,
    k: usize,
    w: f32,
    /// What its space grows in a justified line.
    more: f32,
    /// Start and end in the text of the piece.
    part: (usize, usize),
    level: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_text_is_made_to_fit() {
        let read = |x: &str| Node::read(x.as_bytes()).unwrap();
        let (none, fit, sized, not) = (read("<bodyPr/>"), read("<bodyPr><normAutofit/></bodyPr>"), read("<bodyPr><normAutofit fontScale='70000' lnSpcReduction='20000'/></bodyPr>"), read("<bodyPr><noAutofit/></bodyPr>"));
        assert_eq!(fit_scale(&[&none]), ((1., 0.), false));
        assert_eq!(fit_scale(&[&sized, &fit]), ((0.7, 0.2), false));
        assert_eq!(fit_scale(&[&fit, &none]), ((1., 0.), true));
        assert_eq!(fit_scale(&[&none, &fit]), ((1., 0.), false));
        // The size of the layout's sample text says nothing about this one.
        assert_eq!(fit_scale(&[&none, &sized]), ((1., 0.), false));
        assert_eq!(fit_scale(&[&not, &fit]), ((1., 0.), false));
    }
    #[test]
    fn numbers_in_circles() {
        let n = |k| [0, 1, 10, 11, 20, 21, 35, 36, 50, 51].map(|n| numeral(n, k)).concat();
        assert_eq!(n("circleNumDbPlain"), "0①⑩⑪⑳㉑㉟㊱㊿51");
        assert_eq!(n("circleNumWdBlackPlain"), "0❶❿⓫⓴㉑㉟㊱㊿51");
    }
}

#[cfg(test)]
mod column_tests {
    use super::column_height;

    #[test]
    fn huge_lines_end_too() {
        let rows: Vec<(usize, usize, f32, f32)> = (0..90).map(|k| (k, 0, 0., 3e7)).collect();
        let high = column_height(&rows, 3, 90. * 3e7);
        assert!((high / (30. * 3e7) - 1.).abs() < 0.05, "{high}");
        assert!(column_height(&rows, 3, f32::INFINITY).is_infinite());
    }
}
