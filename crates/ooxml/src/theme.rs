//! Theme colours and DrawingML colours.
use crate::xml::Node;

pub mod change;
pub mod values;
pub mod next;
pub mod picked;

/// 0xRRGGBB
pub type Color = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// dk1 lt1 dk2 lt2 accent1..6 hlink folHlink
    pub colors: [Color; 12],
    /// dk1 lt1 dk2 lt2 as the theme has them, when `colors` starts with those a map puts in the
    /// place of the text and the background.
    pub unmapped: Option<[Color; 4]>,
    pub major: String,
    pub minor: String,
    /// Width in points of its thin, middle and thick lines (`lnStyleLst`), where it says it.
    pub lines: [Option<f32>; 3],
}

/// What the letters of a new chart and its grid come from: the colour of the theme and its name,
/// `lumMod` and `lumOff`. On white they are 595959 and D9D9D9.
pub const GREYS: [(usize, &str, u32, u32); 2] = [(0, "tx1", 65_000, 35_000), (1, "bg1", 70_000, 15_000)];

impl Default for Theme {
    fn default() -> Self {
        Theme {
            colors: [
                0, 0xFFFFFF, 0x44546A, 0xE7E6E6, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5,
                0x70AD47, 0x0563C1, 0x954F72,
            ],
            unmapped: None,
            major: "Calibri Light".into(),
            minor: "Calibri".into(),
            lines: [None; 3],
        }
    }
}

/// Most bytes kept of a font name read from a file. Office takes 31 characters; a longer name
/// is no font, and copied into every style it costs memory.
pub const MAX_FONT_NAME: usize = 256;

/// `n` cut to `MAX_FONT_NAME` bytes, at a character boundary.
pub fn font_name(n: &str) -> &str {
    &n[..n.floor_char_boundary(MAX_FONT_NAME)]
}

pub fn hex(s: &str) -> Option<Color> {
    let s = s.trim_start_matches('#');
    let s = if s.len() == 8 { s.get(2..)? } else { s };
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

pub const COLOR_NAMES: [&str; 12] = [
    "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];
/// The part of a theme with these colours (dk1, lt1, dk2, lt2, accents, links) and letters.
pub fn xml(name: &str, colors: &[u32; 12], heading: &str, body: &str) -> String {
    let colors: String = COLOR_NAMES.iter().zip(colors).map(|(k, v)| format!("<a:{k}><a:srgbClr val=\"{v:06X}\"/></a:{k}>")).collect();
    let plain = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let ln = |w: u32| format!("<a:ln w=\"{w}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>");
    let font = |f: &str| format!("<a:latin typeface=\"{}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>", crate::tree::escape(f));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{name}\"><a:themeElements><a:clrScheme name=\"RustyOffice\">{colors}</a:clrScheme><a:fontScheme name=\"RustyOffice\"><a:majorFont>{}</a:majorFont><a:minorFont>{}</a:minorFont></a:fontScheme><a:fmtScheme name=\"RustyOffice\"><a:fillStyleLst>{plain}{plain}{plain}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{plain}{plain}{plain}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        font(heading),
        font(body),
        ln(6350),
        ln(12700),
        ln(19050)
    )
}

impl Theme {
    pub fn read(n: &Node) -> Theme {
        let mut t = Theme::default();
        if let Some(c) = n.find("clrScheme") {
            for (i, label) in COLOR_NAMES.iter().enumerate() {
                if let Some(v) = c.child(label).and_then(|x| x.children.first()) {
                    if let Some(h) = v.attr("lastClr").or(v.attr("val")).and_then(hex) {
                        t.colors[i] = h;
                    }
                }
            }
        }
        if let Some(l) = n.find("lnStyleLst") {
            for (w, x) in t.lines.iter_mut().zip(l.all_items("ln")) {
                *w = x.num::<f32>("w").filter(|w| w.is_finite() && *w >= 0.).map(|w| w / 12_700.);
            }
        }
        for (label, d) in [("majorFont", &mut t.major), ("minorFont", &mut t.minor)] {
            if let Some(f) = n.find(label).and_then(|f| f.child("latin")).and_then(|l| l.attr("typeface")) {
                if !f.is_empty() {
                    *d = font_name(f).into();
                }
            }
        }
        t
    }

    /// The width in points of the line of a shape that does not say it, by the `lnRef` of its style.
    pub fn line_width(&self, style: Option<&Node>) -> Option<f32> {
        *self.lines.get(style?.num::<usize>("idx")?.checked_sub(1)?)?
    }

    /// DrawingML and Word names.
    pub fn by_name(&self, n: &str) -> Option<Color> {
        let i = match n {
            "tx1" | "text1" | "dark1" => 0,
            "bg1" | "background1" | "light1" => 1,
            "tx2" | "text2" | "dark2" => 2,
            "bg2" | "background2" | "light2" => 3,
            "hyperlink" => 10,
            "followedHyperlink" => 11,
            _ => COLOR_NAMES.iter().position(|x| *x == n)?,
        };
        match self.unmapped {
            Some(c) if i < 4 && n == COLOR_NAMES[i] => Some(c[i]),
            _ => Some(self.colors[i]),
        }
    }

    /// The letters of a new chart and its grid. The letters are the text of the theme, lighter, as
    /// Office does; the grid comes from the background, so that it is as faint on a dark one.
    pub fn chart_greys(&self) -> [Color; 2] {
        GREYS.map(|(k, _, by, more)| {
            let (h, s, l) = to_hsl(self.colors[k]);
            from_hsl(h, s, l * by as f64 / 100_000. + more as f64 / 100_000.)
        })
    }

    /// Excel index, where light and dark are swapped.
    pub fn by_index(&self, i: usize, tint_amount: f64) -> Option<Color> {
        let i = match i {
            0 => 1,
            1 => 0,
            2 => 3,
            3 => 2,
            _ => i,
        };
        self.colors.get(i).map(|c| tint(*c, tint_amount))
    }

    /// First direct colour inside `n` (for example `solidFill`), blended with white if translucent.
    pub fn color_dml(&self, n: &Node) -> Option<Color> {
        let (c, a) = self.color_alpha(n, None)?;
        Some(if a < 1. { mix(0xFFFFFF, c, a) } else { c })
    }
    /// Colour and opacity. `ph` is the colour that replaces `phClr` in the theme styles.
    pub fn color_alpha(&self, n: &Node, ph: Option<Color>) -> Option<(Color, f64)> {
        let c = n.children.iter().find(|h| h.name.ends_with("Clr"))?;
        let pct = |k: &str| c.num::<f64>(k).unwrap_or(0.) / 100_000.;
        let mut v = match &*c.name {
            "srgbClr" => hex(c.attr("val")?)?,
            "sysClr" => c.attr("lastClr").and_then(hex).unwrap_or(if c.attr("val") == Some("window") { 0xFFFFFF } else { 0 }),
            "schemeClr" if c.attr("val") == Some("phClr") => ph?,
            "schemeClr" => self.by_name(c.attr("val")?)?,
            "prstClr" => preset(c.attr("val")?),
            "scrgbClr" => from_light(pct("r")) << 16 | from_light(pct("g")) << 8 | from_light(pct("b")),
            "hslClr" => from_hsl(c.num::<f64>("hue").unwrap_or(0.) / 21_600_000., pct("sat"), pct("lum")),
            _ => return None,
        };
        let mut alpha = 1.;
        // The changes of light go one after another without rounding between them.
        let mut finely = None;
        for m in &c.children {
            let k = m.num::<f64>("val").unwrap_or(100000.) / 100000.;
            let (h, s, l) = finely.unwrap_or_else(|| to_hsl(v));
            let new = match &*m.name {
                "lumMod" => (h, s, l * k),
                "lumOff" => (h, s, l + k),
                "lum" => (h, s, k),
                "satMod" => (h, s * k, l),
                "satOff" => (h, s + k, l),
                "sat" => (h, k, l),
                "hue" => (k / 216., s, l),
                "hueMod" => (h * k, s, l),
                "hueOff" => (h + k / 216., s, l),
                "comp" => (h + 0.5, s, l),
                n => {
                    match n {
                        "tint" => v = lit(v, |x| 1. - (1. - x) * k.clamp(0., 1.)),
                        "shade" => v = lit(v, |x| x * k.clamp(0., 1.)),
                        "inv" => v = !v & 0xFFFFFF,
                        // As much of each one as the eye sees.
                        "gray" => v = ([16, 8, 0].iter().zip([0.22, 0.72, 0.06]).map(|(d, k)| (v >> d & 255) as f64 * k).sum::<f64>().round() as u32) * 0x10101,
                        "alpha" => alpha = k.clamp(0., 1.),
                        "alphaMod" => alpha = (alpha * k).clamp(0., 1.),
                        "alphaOff" => alpha = (alpha + k).clamp(0., 1.),
                        _ => {}
                    }
                    if matches!(n, "tint" | "shade" | "inv" | "gray") {
                        finely = None;
                    }
                    continue;
                }
            };
            let new = (new.0, new.1.clamp(0., 1.), new.2.clamp(0., 1.));
            v = from_hsl(new.0, new.1, new.2);
            finely = Some(new);
        }
        Some((v, alpha))
    }
}

/// A colour of DrawingML by its name: those of CSS, which may be shortened (`dkBlue`, `medOrchid`).
fn preset(n: &str) -> Color {
    const T: [(&str, Color); 140] = [
        ("aliceblue", 0xF0F8FF), ("antiquewhite", 0xFAEBD7), ("aqua", 0x00FFFF), ("aquamarine", 0x7FFFD4), ("azure", 0xF0FFFF), ("beige", 0xF5F5DC), ("bisque", 0xFFE4C4),
        ("black", 0x000000), ("blanchedalmond", 0xFFEBCD), ("blue", 0x0000FF), ("blueviolet", 0x8A2BE2), ("brown", 0xA52A2A), ("burlywood", 0xDEB887), ("cadetblue", 0x5F9EA0),
        ("chartreuse", 0x7FFF00), ("chocolate", 0xD2691E), ("coral", 0xFF7F50), ("cornflowerblue", 0x6495ED), ("cornsilk", 0xFFF8DC), ("crimson", 0xDC143C), ("cyan", 0x00FFFF),
        ("darkblue", 0x00008B), ("darkcyan", 0x008B8B), ("darkgoldenrod", 0xB8860B), ("darkgray", 0xA9A9A9), ("darkgreen", 0x006400), ("darkkhaki", 0xBDB76B),
        ("darkmagenta", 0x8B008B), ("darkolivegreen", 0x556B2F), ("darkorange", 0xFF8C00), ("darkorchid", 0x9932CC), ("darkred", 0x8B0000), ("darksalmon", 0xE9967A),
        ("darkseagreen", 0x8FBC8F), ("darkslateblue", 0x483D8B), ("darkslategray", 0x2F4F4F), ("darkturquoise", 0x00CED1), ("darkviolet", 0x9400D3), ("deeppink", 0xFF1493),
        ("deepskyblue", 0x00BFFF), ("dimgray", 0x696969), ("dodgerblue", 0x1E90FF), ("firebrick", 0xB22222), ("floralwhite", 0xFFFAF0), ("forestgreen", 0x228B22),
        ("fuchsia", 0xFF00FF), ("gainsboro", 0xDCDCDC), ("ghostwhite", 0xF8F8FF), ("gold", 0xFFD700), ("goldenrod", 0xDAA520), ("gray", 0x808080), ("green", 0x008000),
        ("greenyellow", 0xADFF2F), ("honeydew", 0xF0FFF0), ("hotpink", 0xFF69B4), ("indianred", 0xCD5C5C), ("indigo", 0x4B0082), ("ivory", 0xFFFFF0), ("khaki", 0xF0E68C),
        ("lavender", 0xE6E6FA), ("lavenderblush", 0xFFF0F5), ("lawngreen", 0x7CFC00), ("lemonchiffon", 0xFFFACD), ("lightblue", 0xADD8E6), ("lightcoral", 0xF08080),
        ("lightcyan", 0xE0FFFF), ("lightgoldenrodyellow", 0xFAFAD2), ("lightgray", 0xD3D3D3), ("lightgreen", 0x90EE90), ("lightpink", 0xFFB6C1), ("lightsalmon", 0xFFA07A),
        ("lightseagreen", 0x20B2AA), ("lightskyblue", 0x87CEFA), ("lightslategray", 0x778899), ("lightsteelblue", 0xB0C4DE), ("lightyellow", 0xFFFFE0), ("lime", 0x00FF00),
        ("limegreen", 0x32CD32), ("linen", 0xFAF0E6), ("magenta", 0xFF00FF), ("maroon", 0x800000), ("mediumaquamarine", 0x66CDAA), ("mediumblue", 0x0000CD),
        ("mediumorchid", 0xBA55D3), ("mediumpurple", 0x9370DB), ("mediumseagreen", 0x3CB371), ("mediumslateblue", 0x7B68EE), ("mediumspringgreen", 0x00FA9A),
        ("mediumturquoise", 0x48D1CC), ("mediumvioletred", 0xC71585), ("midnightblue", 0x191970), ("mintcream", 0xF5FFFA), ("mistyrose", 0xFFE4E1), ("moccasin", 0xFFE4B5),
        ("navajowhite", 0xFFDEAD), ("navy", 0x000080), ("oldlace", 0xFDF5E6), ("olive", 0x808000), ("olivedrab", 0x6B8E23), ("orange", 0xFFA500), ("orangered", 0xFF4500),
        ("orchid", 0xDA70D6), ("palegoldenrod", 0xEEE8AA), ("palegreen", 0x98FB98), ("paleturquoise", 0xAFEEEE), ("palevioletred", 0xDB7093), ("papayawhip", 0xFFEFD5),
        ("peachpuff", 0xFFDAB9), ("peru", 0xCD853F), ("pink", 0xFFC0CB), ("plum", 0xDDA0DD), ("powderblue", 0xB0E0E6), ("purple", 0x800080), ("red", 0xFF0000),
        ("rosybrown", 0xBC8F8F), ("royalblue", 0x4169E1), ("saddlebrown", 0x8B4513), ("salmon", 0xFA8072), ("sandybrown", 0xF4A460), ("seagreen", 0x2E8B57), ("seashell", 0xFFF5EE),
        ("sienna", 0xA0522D), ("silver", 0xC0C0C0), ("skyblue", 0x87CEEB), ("slateblue", 0x6A5ACD), ("slategray", 0x708090), ("snow", 0xFFFAFA), ("springgreen", 0x00FF7F),
        ("steelblue", 0x4682B4), ("tan", 0xD2B48C), ("teal", 0x008080), ("thistle", 0xD8BFD8), ("tomato", 0xFF6347), ("turquoise", 0x40E0D0), ("violet", 0xEE82EE),
        ("wheat", 0xF5DEB3), ("white", 0xFFFFFF), ("whitesmoke", 0xF5F5F5), ("yellow", 0xFFFF00), ("yellowgreen", 0x9ACD32),
    ];
    let n = n.to_ascii_lowercase().replace("grey", "gray");
    let long = [("dk", "dark"), ("lt", "light"), ("med", "medium")].iter().find_map(|(a, b)| Some(format!("{b}{}", n.strip_prefix(a)?)));
    let find = |n: &str| T.iter().find(|t| t.0 == n).map(|t| t.1);
    find(&n).or_else(|| find(&long?)).unwrap_or(0)
}

/// `k` = 1 devuelve `b`; 0 devuelve `a`.
pub fn mix(a: Color, b: Color, k: f64) -> Color {
    let k = k.clamp(0., 1.);
    let f = |d: u32| {
        let (x, y) = ((a >> d & 255) as f64, (b >> d & 255) as f64);
        ((x + (y - x) * k).round() as u32) << d
    };
    f(16) | f(8) | f(0)
}

/// A level of a channel from the light it gives, from 0 to 1.
fn from_light(x: f64) -> u32 {
    ((if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 }).clamp(0., 1.) * 255.).round() as u32
}
/// Changes the light of each channel: the `tint` and `shade` of DrawingML mix light, not levels.
fn lit(c: Color, f: impl Fn(f64) -> f64) -> Color {
    let one = |d: u32| {
        let x = (c >> d & 255) as f64 / 255.;
        from_light(f(if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) })) << d
    };
    one(16) | one(8) | one(0)
}

pub fn tint(c: Color, t: f64) -> Color {
    if t == 0. {
        return c;
    }
    let (h, s, l) = to_hsl(c);
    from_hsl(h, s, if t < 0. { l * (1. + t) } else { l * (1. - t) + t })
}

fn to_hsl(c: Color) -> (f64, f64, f64) {
    let [r, g, b] = [16, 8, 0].map(|d| (c >> d & 255) as f64 / 255.);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((mx + mn) / 2., mx - mn);
    if d == 0. {
        return (0., 0., l);
    }
    let s = if l > 0.5 { d / (2. - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if mx == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    (h / 6., s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> Color {
    let l = l.clamp(0., 1.);
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let f = |t: f64| {
        let t = t.rem_euclid(1.);
        let v = if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        };
        (v * 255.).round().clamp(0., 255.) as u32
    };
    f(h + 1. / 3.) << 16 | f(h) << 8 | f(h - 1. / 3.)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A letter may be called anything.
    #[test]
    fn the_name_of_a_letter_does_not_break_the_theme() {
        let x = xml("x", &[0; 12], "A & <B>", "\"C\"");
        assert!(crate::tree::Tree::read(x.as_bytes()).is_ok());
        assert!(x.contains("typeface=\"A &amp; &lt;B") && x.contains("typeface=\"&quot;C&quot;\""), "{x}");
    }
    /// Found by the fuzzer: a theme font of a megabyte was copied into every style of the ODP
    /// written from the presentation (320 MB for a 28 KB file).
    #[test]
    fn theme_font_names_are_cut() {
        let x = format!("<a:theme><a:fontScheme><a:majorFont><a:latin typeface='{}'/></a:majorFont><a:minorFont><a:latin typeface='Carlito'/></a:minorFont></a:fontScheme></a:theme>", "ñ".repeat(500_000));
        let t = Theme::read(&Node::read(x.as_bytes()).unwrap());
        assert_eq!((t.major.len(), &*t.minor), (MAX_FONT_NAME, "Carlito"));
        assert_eq!(font_name(&format!("a{}", "ñ".repeat(200))).len(), 255);
    }
    #[test]
    fn colours_by_name_and_what_is_done_to_them() {
        let of = |n: &str| Theme::default().color_dml(&Node::read(format!("<a:solidFill><a:prstClr val='{n}'/></a:solidFill>").as_bytes()).unwrap()).unwrap();
        for (n, c) in [("orchid", 0xDA70D6), ("medSeaGreen", 0x3CB371), ("dkSlateGrey", 0x2F4F4F), ("ltPink", 0xFFB6C1), ("dkGray", 0xA9A9A9), ("black", 0)] {
            assert_eq!(of(n), c, "{n}");
        }
        let of = |x: &str| Theme::default().color_dml(&Node::read(format!("<a:solidFill><a:srgbClr val='FF0000'>{x}</a:srgbClr></a:solidFill>").as_bytes()).unwrap()).unwrap();
        for (x, c) in [("<a:comp/>", 0x00FFFF), ("<a:hue val='7200000'/>", 0x00FF00), ("<a:gray/>", 0x383838), ("<a:sat val='0'/>", 0x808080)] {
            assert_eq!(of(x), c, "{x}");
        }
    }
    /// The bands of the default table of PowerPoint and the outline of its shapes, in the themes
    /// of 2007 and 2013.
    #[test]
    fn tint_and_shade_mix_light() {
        let of = |c: &str, m: &str, k: u32| {
            let n = Node::read(format!("<a:solidFill><a:srgbClr val='{c}'><a:{m} val='{k}'/></a:srgbClr></a:solidFill>").as_bytes()).unwrap();
            Theme::default().color_dml(&n).unwrap()
        };
        assert_eq!((of("4F81BD", "tint", 40_000), of("4F81BD", "tint", 20_000)), (0xD0D8E8, 0xE9EDF4));
        assert_eq!((of("5B9BD5", "tint", 40_000), of("5B9BD5", "tint", 20_000)), (0xD2DEEF, 0xEAEFF7));
        assert_eq!((of("4F81BD", "shade", 50_000), of("5B9BD5", "shade", 50_000)), (0x385D8A, 0x41719C));
        assert_eq!((of("123456", "tint", 100_000), of("123456", "shade", 100_000)), (0x123456, 0x123456));
        assert_eq!((of("123456", "tint", 0), of("123456", "shade", 0)), (0xFFFFFF, 0));
    }
    #[test]
    fn widths_of_the_lines() {
        let ln = |w: &str| format!("<a:ln{w}><a:solidFill/></a:ln>");
        let read = |v: &[&str]| Theme::read(&Node::read(format!("<a:theme><a:fmtScheme><a:lnStyleLst>{}</a:lnStyleLst></a:fmtScheme></a:theme>", v.iter().map(|w| ln(w)).collect::<String>()).as_bytes()).unwrap());
        let t = read(&[" w='9525'", " w='25400'", " w='38100'", " w='1'"]);
        let of = |t: &Theme, i: &str| t.line_width(Some(&Node::read(format!("<a:lnRef idx='{i}'/>").as_bytes()).unwrap()));
        assert_eq!(["0", "1", "2", "3", "4", "-1", "x"].map(|i| of(&t, i)), [None, Some(0.75), Some(2.), Some(3.), None, None, None]);
        assert_eq!((t.line_width(None), of(&read(&["", " w='nan'", " w='-5'"]), "1"), read(&["", " w='nan'", " w='-5'"]).lines), (None, None, [None; 3]));
    }
    #[test]
    fn tints() {
        assert_eq!(tint(0, 0.5), 0x808080);
        assert_eq!(tint(0x4472C4, 0.), 0x4472C4);
        assert_eq!(tint(0xFFFFFF, -0.5), 0x808080);
        assert_eq!(hex("FF112233"), Some(0x112233));
        assert_eq!(hex("auto"), None);
    }
}
