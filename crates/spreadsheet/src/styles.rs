use ooxml::format::Format;
use ooxml::theme::{hex, mix, tint, Color, Theme};
use ooxml::light_sort::LightSort as _;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum HAlign {
    #[default]
    General,
    Left,
    Center,
    Right,
    Fill,
    Justify,
    CenterContinuous,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum VAlign {
    Top,
    Center,
    #[default]
    Bottom,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub name: String,
    /// In points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Two lines under the text instead of one.
    pub double: bool,
    /// The underline of accounting: as wide as the cell.
    pub accounting: bool,
    pub strike: bool,
    pub color: Option<Color>,
    /// 1 superscript, -1 subscript.
    pub position: i8,
}
impl Default for Font {
    fn default() -> Self {
        Font {
            name: "Calibri".into(),
            size: 11.,
            bold: false,
            italic: false,
            underline: false,
            double: false,
            accounting: false,
            strike: false,
            color: None,
            position: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Thin,
    Medium,
    Thick,
    Double,
    Points,
    Dashed,
    Hair,
    DashDot,
    DashDotDot,
    MediumDashed,
    MediumDashDot,
    MediumDashDotDot,
    SlantDashDot,
}
pub type Side = Option<(Stroke, Color)>;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Border {
    pub left: Side,
    pub right: Side,
    pub up: Side,
    pub bottom: Side,
    /// Diagonal: down and up.
    pub diag: Side,
    pub diag_down: bool,
    pub diag_up: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Style {
    pub font: u32,
    pub fill: Option<Color>,
    pub border: u32,
    pub format: u32,
    pub h: HAlign,
    pub v: VAlign,
    pub wrap_text: bool,
    /// Justified up to its last line too (`distributed`).
    pub spread: bool,
    pub shrink: bool,
    pub indent: u32,
    /// Degrees, 255 for stacked text.
    pub rotation: i16,
    /// Can be changed even when the sheet is protected.
    pub unlocked: bool,
    /// With the sheet protected the formula is not shown.
    pub hidden: bool,
    /// Its named style (`xfId`, position in `cellStyleXfs`).
    pub named: u16,
    /// TRUE and FALSE are seen as a box, ticked or not.
    pub checkbox: bool,
    /// The background when it is not of one colour; `fill` is then about how it looks.
    pub fancy: Option<Arc<Fancy>>,
}
/// Backgrounds of cells that are not of one colour.
#[derive(Clone, Debug, PartialEq)]
pub enum Fancy {
    /// One of `PATTERNS`, with the colour of its points and the one behind.
    Pattern { kind: &'static str, front: Color, back: Color },
    /// Straight, at those degrees clockwise, or from a rectangle inside the cell (left, top, right and bottom,
    /// as parts of it) out to its sides. Of each colour, where it is.
    Gradient { degrees: f32, from: Option<[f32; 4]>, stops: Vec<(f32, Color)> },
}
/// The patterns of Excel, and how much of the colour in front each one has.
pub const PATTERNS: [(&str, f64); 17] = [
    ("darkGray", 0.75), ("mediumGray", 0.5), ("lightGray", 0.25), ("gray125", 0.125), ("gray0625", 0.0625),
    ("darkHorizontal", 0.5), ("darkVertical", 0.5), ("darkDown", 0.5), ("darkUp", 0.5), ("darkGrid", 0.5), ("darkTrellis", 0.75),
    ("lightHorizontal", 0.25), ("lightVertical", 0.25), ("lightDown", 0.25), ("lightUp", 0.25), ("lightGrid", 0.4375), ("lightTrellis", 0.375),
];
#[derive(Clone, Debug, Default)]
pub struct Dxf {
    /// The colour of a filter by colour, of cells or of letters: the front one of a solid fill.
    pub filter: Option<Color>,
    pub fill: Option<Color>,
    pub color: Option<Color>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub border: Option<Border>,
}
#[derive(Clone, Debug, Default)]
pub struct Styles {
    pub theme: Theme,
    /// Pixels of a digit of the usual letter, in which the widths are said. As when the workbook was
    /// opened: with another letter in Normal, what is kept is how many digits there are.
    digit: f64,
    pub fonts: Vec<Font>,
    pub borders: Vec<Border>,
    formats: Vec<Format>,
    styles: Vec<Style>,
    pub dxf: Vec<Dxf>,
    pub slicer_styles: Vec<crate::slicer_styles::SlicerStyle>,
    /// The styles of tables and pivot tables that are not of Excel.
    pub own_styles: Vec<crate::own_styles::OwnStyle>,
    pub indexed: Vec<Color>,
    pub unknown: usize,
    /// Of the items a format can have (`featurePropertyBag`), those that are checkboxes.
    pub(crate) checks: Arc<[bool]>,
    /// Named cell styles.
    pub cell_styles: Vec<crate::cell_styles::NamedStyle>,
    empty: Style,
    font0: Font,
    border0: Border,
    general: Format,
}

const PALETTE: [Color; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x000000, 0xFFFFFF,
    0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000,
    0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080,
    0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF,
    0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC,
    0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300,
    0x993300, 0x993366, 0x333399, 0x333333,
];

impl Styles {
    pub fn basic(theme: Theme) -> Styles {
        Styles { theme, indexed: PALETTE.to_vec(), ..Default::default() }
    }
    pub fn digit(&self) -> f64 {
        if self.digit > 0. { self.digit } else { 7. }
    }
    /// The widest that a column can be, in pixels.
    pub fn widest(&self) -> f32 {
        ooxml::digits::widest(self.digit()) as f32
    }
    pub fn style(&self, i: u16) -> &Style {
        self.styles.get(i as usize).unwrap_or(&self.empty)
    }
    pub fn font(&self, e: &Style) -> &Font {
        self.fonts.get(e.font as usize).unwrap_or(&self.font0)
    }
    pub fn border(&self, e: &Style) -> &Border {
        self.borders.get(e.border as usize).unwrap_or(&self.border0)
    }
    pub fn format(&self, i: u16) -> &Format {
        self.formats.get(self.style(i).format as usize).unwrap_or(&self.general)
    }
    pub fn add(&mut self, e: Style) {
        self.styles.push(e);
    }
    pub(crate) fn count(&self) -> usize {
        self.styles.len()
    }
    /// The number formats that the book uses, without repeating any, as they are typed.
    pub fn codes(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for f in self.formats.iter().filter(|f| !f.unknown && !f.is_general()) {
            let c = f.local_code();
            if v.len() < 200 && !c.trim().is_empty() && !v.iter().any(|x| *x == c) {
                v.push(c.to_string());
            }
        }
        v
    }
    /// A format, for a style made here.
    pub(crate) fn add_format(&mut self, code: &str) -> u32 {
        self.formats.push(Format::parse(code));
        self.formats.len() as u32 - 1
    }
    pub fn color(&self, n: &Node) -> Option<Color> {
        let t = n.num::<f64>("tint").unwrap_or(0.);
        if let Some(h) = n.attr("rgb").and_then(hex) {
            return Some(tint(h, t));
        }
        if let Some(i) = n.num::<usize>("theme") {
            return self.theme.by_index(i, t);
        }
        n.num::<usize>("indexed").and_then(|i| self.indexed.get(i).copied())
    }
    pub fn read_font(&self, n: &Node) -> Font {
        let on = |k: &str| n.child(k).is_some_and(|x| x.active());
        let under = n.child("u").and_then(|x| x.attr("val")).unwrap_or("");
        Font {
            name: n
                .child("name")
                .or(n.child("rFont"))
                .and_then(|x| x.attr("val"))
                .unwrap_or("Calibri")
                .into(),
            size: n
                .child("sz")
                .and_then(|x| x.num::<f32>("val"))
                .filter(|t| t.is_finite())
                .unwrap_or(11.)
                .clamp(1., 409.),
            bold: on("b"),
            italic: on("i"),
            underline: on("u"),
            double: under.starts_with("double"),
            accounting: under.ends_with("Accounting"),
            strike: on("strike"),
            color: n.child("color").and_then(|c| self.color(c)),
            position: match n.child("vertAlign").and_then(|x| x.attr("val")) {
                Some("superscript") => 1,
                Some("subscript") => -1,
                _ => 0,
            },
        }
    }
    fn fill(&self, n: &Node, dxf: bool) -> Option<Color> {
        if let Some(g) = n.child("gradientFill") {
            let mut c = g.all_items("stop").filter_map(|s| self.color(s.child("color")?));
            let a = c.next()?;
            return Some(c.next().map_or(a, |b| mix(a, b, 0.5)));
        }
        let p = n.child("patternFill")?;
        let fg = p.child("fgColor").and_then(|c| self.color(c));
        let bg = p.child("bgColor").and_then(|c| self.color(c));
        let k = match p.attr("patternType") {
            // In differential formats the useful color is the background one.
            None | Some("solid") if dxf => return bg.or(fg),
            None | Some("none") => return None,
            Some("solid") => return Some(fg.unwrap_or(0)),
            Some("gray125") => 0.125,
            Some("gray0625") => 0.0625,
            Some("darkGray") => 0.75,
            Some("lightGray") => 0.25,
            Some(x) if x.starts_with("light") => 0.25,
            _ => 0.5,
        };
        Some(mix(bg.unwrap_or(0xFFFFFF), fg.unwrap_or(0), k))
    }
    /// One side of a border, by its name.
    pub(crate) fn read_side(&self, n: &Node, side: &str) -> Side {
        let x = n.child(side)?;
        let t = match x.attr("style")? {
            "none" => return None,
            "medium" => Stroke::Medium,
            "thick" => Stroke::Thick,
            "double" => Stroke::Double,
            "dotted" => Stroke::Points,
            "hair" => Stroke::Hair,
            "dashDot" => Stroke::DashDot,
            "dashDotDot" => Stroke::DashDotDot,
            "mediumDashed" => Stroke::MediumDashed,
            "mediumDashDot" => Stroke::MediumDashDot,
            "mediumDashDotDot" => Stroke::MediumDashDotDot,
            "slantDashDot" => Stroke::SlantDashDot,
            s if s.to_ascii_lowercase().contains("dash") => Stroke::Dashed,
            _ => Stroke::Thin,
        };
        Some((t, x.child("color").and_then(|c| self.color(c)).unwrap_or(0)))
    }
    fn read_border(&self, n: &Node) -> Border {
        let l = |k: &str, k2: &str| self.read_side(n, if n.child(k).is_some() { k } else { k2 });
        let on = |k: &str| matches!(n.attr(k), Some("1" | "true"));
        Border {
            left: l("left", "start"),
            right: l("right", "end"),
            up: l("top", "top"),
            bottom: l("bottom", "bottom"),
            diag: l("diagonal", "diagonal"),
            diag_down: on("diagonalDown"),
            diag_up: on("diagonalUp"),
        }
    }
    /// Whether the book may have checkboxes in its cells.
    pub fn any_checkbox(&self) -> bool {
        self.checks.contains(&true)
    }
    /// Those of the same book, that have changed.
    pub(crate) fn again(&self, n: &Node) -> Styles {
        Styles { digit: self.digit, ..Styles::read_with(n, self.theme.clone(), self.checks.clone()) }
    }
    /// The background, if it is not of one colour.
    fn fancy(&self, n: &Node) -> Option<Fancy> {
        const MOST: usize = 32;
        if let Some(g) = n.child("gradientFill") {
            let part = |v: Option<f32>| v.filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 1.);
            let mut stops: Vec<(f32, Color)> = g.all_items("stop").filter_map(|s| Some((part(s.num("position")), self.color(s.child("color")?)?))).take(MOST).collect();
            stops.light_sort_by(|a, b| a.0.total_cmp(&b.0));
            if stops.len() < 2 {
                return None;
            }
            let from = (g.attr("type") == Some("path")).then(|| {
                let [l, t, r, b] = ["left", "top", "right", "bottom"].map(|k| part(g.num(k)));
                [l.min(r), t.min(b), l.max(r), t.max(b)]
            });
            return Some(Fancy::Gradient { degrees: g.num::<f32>("degree").filter(|d| d.is_finite()).unwrap_or(0.).rem_euclid(360.), from, stops });
        }
        let p = n.child("patternFill")?;
        let kind = PATTERNS.iter().find(|k| Some(k.0) == p.attr("patternType"))?.0;
        let color = |k: &str| p.child(k).and_then(|c| self.color(c));
        Some(Fancy::Pattern { kind, front: color("fgColor").unwrap_or(0), back: color("bgColor").unwrap_or(0xFFFFFF) })
    }
    pub fn read(n: &Node, theme: Theme) -> Styles {
        Styles::read_with(n, theme, Default::default())
    }
    pub(crate) fn read_with(n: &Node, theme: Theme, checks: Arc<[bool]>) -> Styles {
        let mut e = Styles::basic(theme);
        e.checks = checks;
        e.digit = ooxml::digits::of_styles(n);
        if let Some(c) = n.path(&["colors", "indexedColors"]) {
            for (i, x) in c.all_items("rgbColor").enumerate().take(64) {
                if let Some(h) = x.attr("rgb").and_then(hex) {
                    e.indexed[i] = h;
                }
            }
        }
        let list = |k: &str| n.child(k).map(|x| x.children.as_slice()).unwrap_or(&[]);
        e.fonts = list("fonts").iter().map(|f| e.read_font(f)).collect();
        e.borders = list("borders").iter().map(|b| e.read_border(b)).collect();
        let fills: Vec<_> = list("fills").iter().map(|f| (e.fill(f, false), e.fancy(f).map(Arc::new))).collect();
        let own_items: HashMap<u32, &str> = list("numFmts")
            .iter()
            .filter_map(|f| Some((f.num("numFmtId")?, f.attr("formatCode")?)))
            .collect();
        let mut seen: HashMap<u32, u32> = HashMap::new();
        for x in list("cellXfs").iter().take(65536) {
            let id = x.num::<u32>("numFmtId").unwrap_or(0);
            let format = *seen.entry(id).or_insert_with(|| {
                let f = match own_items.get(&id) {
                    Some(c) => Format::parse(c),
                    None => Format::builtin(id),
                };
                e.unknown += f.unknown as usize;
                e.formats.push(f);
                e.formats.len() as u32 - 1
            });
            let a = x.child("alignment");
            let at = |k: &str| a.and_then(|a| a.attr(k));
            let is_set = |k: &str| matches!(at(k), Some("1" | "true"));
            let rotation = a.and_then(|a| a.num::<i16>("textRotation")).unwrap_or(0);
            let fill = x.num::<usize>("fillId").and_then(|i| fills.get(i));
            e.styles.push(Style {
                font: x.num("fontId").unwrap_or(0),
                fill: fill.and_then(|f| f.0),
                fancy: fill.and_then(|f| f.1.clone()),
                checkbox: !e.checks.is_empty() && x.child("extLst").and_then(|x| x.find("xfComplement")).and_then(|x| x.num::<usize>("i")).is_some_and(|i| e.checks.get(i) == Some(&true)),
                border: x.num("borderId").unwrap_or(0),
                format,
                h: match at("horizontal") {
                    Some("left") => HAlign::Left,
                    Some("center") => HAlign::Center,
                    Some("right") => HAlign::Right,
                    Some("fill") => HAlign::Fill,
                    Some("justify" | "distributed") => HAlign::Justify,
                    Some("centerContinuous") => HAlign::CenterContinuous,
                    _ => HAlign::General,
                },
                v: match at("vertical") {
                    Some("top") | Some("justify") => VAlign::Top,
                    Some("center") | Some("distributed") => VAlign::Center,
                    _ => VAlign::Bottom,
                },
                wrap_text: is_set("wrapText") || matches!(at("horizontal"), Some("justify" | "distributed")),
                spread: at("horizontal") == Some("distributed"),
                shrink: is_set("shrinkToFit"),
                indent: a.and_then(|a| a.num("indent")).unwrap_or(0).min(250),
                unlocked: x.child("protection").is_some_and(|p| matches!(p.attr("locked"), Some("0" | "false"))),
                hidden: x.child("protection").is_some_and(|p| matches!(p.attr("hidden"), Some("1" | "true"))),
                named: x.num("xfId").unwrap_or(0),
                rotation: match rotation {
                    91..=180 => 90 - rotation,
                    0..=90 | 255 => rotation,
                    _ => 0,
                },
            });
        }
        e.cell_styles = crate::cell_styles::read(n);
        e.dxf = list("dxfs").iter().map(|d| e.read_dxf(d)).collect();
        e.slicer_styles = crate::slicer_styles::read(&e, n);
        e.own_styles = crate::own_styles::read(&e, n);
        e
    }
    /// A differential format.
    pub(crate) fn read_dxf(&self, d: &Node) -> Dxf {
        let f = d.child("font");
        let on = |k: &str| f.and_then(|f| f.child(k)).map(|x| x.active());
        let solid = d.child("fill").and_then(|x| x.child("patternFill")).filter(|x| x.attr("patternType") == Some("solid"));
        Dxf {
            filter: solid.and_then(|x| x.child("fgColor").or(x.child("bgColor"))).and_then(|c| self.color(c)),
            fill: d.child("fill").and_then(|x| self.fill(x, true)),
            color: f.and_then(|f| f.child("color")).and_then(|c| self.color(c)),
            bold: on("b"),
            italic: on("i"),
            underline: on("u"),
            strike: on("strike"),
            border: d.child("border").map(|b| self.read_border(b)),
        }
    }
}
