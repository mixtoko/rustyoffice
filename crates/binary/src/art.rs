//! OfficeArt: the drawings of the old binary formats. Records, properties and the parts of
//! DrawingML that are the same in Word and in PowerPoint.
use ooxml::light_sort::LightSort as _;
use crate::reading::{i32_, u16_, u32_};
use std::fmt::Write as _;

/// Depth of groups inside groups.
const MAX_LEVEL: usize = 16;
/// Points and stops of a free form or a gradient.
const MAX_POINTS: usize = 100_000;
const MAX_STOPS: usize = 64;

/// Record at `p`: version and instance, type and data (clipped to what is there).
fn record(b: &[u8], p: usize) -> Option<(u16, u16, &[u8], usize)> {
    let header = b.get(p..p.checked_add(8)?)?;
    let begin = p + 8;
    let end = begin.saturating_add(u32_(header, 4) as usize).min(b.len());
    Some((u16_(header, 0) >> 4, u16_(header, 2), &b[begin..end], end))
}
/// Consecutive records: instance, type and data.
pub fn records(b: &[u8]) -> impl Iterator<Item = (u16, u16, &[u8])> {
    let mut p = 0;
    std::iter::from_fn(move || {
        let (i, t, d, end) = record(b, p)?;
        p = end;
        Some((i, t, d))
    })
}
pub fn child(b: &[u8], kind: u16) -> Option<&[u8]> {
    records(b).find(|r| r.1 == kind).map(|r| r.2)
}

/// Properties of a shape: number, value and, if it does not fit in four bytes, its data.
#[derive(Clone, Default)]
pub struct Props<'a>(Vec<(u16, u32, &'a [u8])>);
impl<'a> Props<'a> {
    /// Adds those of an `OfficeArtFOPT` of `n` properties. The last ones win.
    pub fn read(&mut self, n: u16, d: &'a [u8]) {
        let n = (n as usize).min(d.len() / 6);
        let mut data = d.get(6 * n..).unwrap_or(&[]);
        for k in 0..n {
            let (id, v) = (u16_(d, 6 * k), u32_(d, 6 * k + 2));
            let mut x = &[][..];
            if id & 0x8000 != 0 {
                let mut len = v as usize;
                // The size of a list may leave out its own header (count, room and element size).
                if matches!(id & 0x3FFF, 0x145 | 0x146 | 0x151 | 0x152 | 0x155..=0x157 | 0x197 | 0x1CF | 0x383) {
                    let each = u16_(data, 4);
                    if len == u16_(data, 0) as usize * if each == 0xFFF0 { 4 } else { each as usize } {
                        len += 6;
                    }
                }
                (x, data) = data.split_at(len.min(data.len()));
            }
            self.0.push((id & 0x3FFF, v, x));
        }
    }
    pub fn set(&mut self, id: u16, v: u32, data: &'a [u8]) {
        self.0.push((id, v, data));
    }
    pub fn count(&self) -> usize {
        self.0.len()
    }
    pub fn get(&self, id: u16) -> Option<u32> {
        self.0.iter().rev().find(|p| p.0 == id).map(|p| p.1)
    }
    pub fn data(&self, id: u16) -> &'a [u8] {
        self.0.iter().rev().find(|p| p.0 == id).map_or(&[], |p| p.2)
    }
    /// A bit of a property of flags, if it says something about it.
    pub fn flag(&self, id: u16, bit: u32) -> Option<bool> {
        self.0.iter().rev().find(|p| p.0 == id && p.1 & bit << 16 != 0).map(|p| p.1 & bit != 0)
    }
    pub fn fixed(&self, id: u16) -> Option<f64> {
        self.get(id).map(|v| v as i32 as f64 / 65536.)
    }
}

/// A shape, or a group of them.
#[derive(Default)]
pub struct Shape<'a> {
    pub id: u32,
    pub kind: u16,
    pub flags: u32,
    pub props: Props<'a>,
    /// Place inside its group: left, top, right and bottom.
    pub place: [i64; 4],
    /// Rectangle of a group in the units of what it has inside.
    pub inside: [i64; 4],
    /// Reference to its text, as the program that wrote it understands it.
    pub text: Option<u32>,
    pub children: Vec<Shape<'a>>,
}
fn rect(d: &[u8]) -> [i64; 4] {
    [0, 4, 8, 12].map(|i| i32_(d, i) as i64)
}

/// Reads a shape (0xF004) or a group (0xF003). `left`: shapes that may still be read.
pub fn shape<'a>(kind: u16, d: &'a [u8], level: usize, left: &mut usize) -> Option<Shape<'a>> {
    if level > MAX_LEVEL || *left == 0 {
        return None;
    }
    *left -= 1;
    if kind == 0xF003 {
        let mut v = records(d).filter(|r| matches!(r.1, 0xF003 | 0xF004));
        // The first one describes the group itself.
        let (_, t, x) = v.next()?;
        let mut g = shape(t, x, level + 1, left)?;
        g.children.extend(v.map_while(|(_, t, x)| if *left == 0 { None } else { Some(shape(t, x, level + 1, left)) }).flatten());
        return Some(g);
    }
    let mut s = Shape::default();
    for (i, t, x) in records(d) {
        match t {
            0xF009 => s.inside = rect(x),
            0xF00A => (s.kind, s.id, s.flags) = (i, u32_(x, 0), u32_(x, 4)),
            0xF00B | 0xF121 | 0xF122 => s.props.read(i, x),
            0xF00F => s.place = rect(x),
            0xF00D if x.len() >= 4 => s.text = Some(u32_(x, 0)),
            _ => {}
        }
    }
    Some(s)
}

/// Degrees a shape is turned, and whether its place is stored as if it were already turned.
pub fn turned(v: Option<u32>) -> (f64, bool) {
    let degrees = (v.unwrap_or(0) as i32 as f64 / 65536.).rem_euclid(360.);
    (degrees, (45. ..135.).contains(&degrees) || (225. ..315.).contains(&degrees))
}

/// `a:srcRect` with what is cropped of a picture, if anything is.
pub fn crop(p: &Props) -> String {
    let c = |id| (p.fixed(id).unwrap_or(0.) * 100_000.).clamp(-1e6, 1e6) as i64;
    let v = [("l", c(0x102)), ("t", c(0x100)), ("r", c(0x103)), ("b", c(0x101))];
    if v.iter().all(|x| x.1 == 0) {
        return String::new();
    }
    let mut o = String::from("<a:srcRect");
    for (k, v) in v {
        let _ = write!(o, " {k}=\"{v}\"");
    }
    o + "/>"
}

/// Fill with a colour, or a gradient between two or more. `rgb` gives the colour of a value.
pub fn fill(p: &Props, rgb: &dyn Fn(u32) -> Option<u32>, default: u32) -> String {
    let front = p.get(0x181).and_then(rgb).unwrap_or(default);
    let color = |v: Option<u32>, d| match v {
        // The colour of the fill, made darker or lighter.
        Some(v) if v >> 24 & 0x10 != 0 && v & 0xF0 == 0xF0 => {
            let k = v >> 16 & 0xFF;
            let part = |s: u32| {
                let c = front >> s & 0xFF;
                match v >> 8 & 0xF {
                    1 => c * k / 255,
                    2 => 255 - (255 - c) * k / 255,
                    _ => c,
                }
            };
            part(16) << 16 | part(8) << 8 | part(0)
        }
        v => v.and_then(rgb).unwrap_or(d),
    };
    let one = |c: u32, alpha: f64| {
        if alpha < 0.999 {
            format!("<a:srgbClr val=\"{c:06X}\"><a:alpha val=\"{}\"/></a:srgbClr>", (alpha.clamp(0., 1.) * 100_000.) as u32)
        } else {
            format!("<a:srgbClr val=\"{c:06X}\"/>")
        }
    };
    let back = color(p.get(0x183), 0xFFFFFF);
    let (a0, a1) = (p.fixed(0x182).unwrap_or(1.), p.fixed(0x184).unwrap_or(1.));
    let kind = p.get(0x180).unwrap_or(0);
    if !(4..=8).contains(&kind) {
        return format!("<a:solidFill>{}</a:solidFill>", one(front, a0));
    }
    let mut stops: Vec<(f64, u32, f64)> = vec![];
    let x = p.data(0x197);
    if x.len() > 6 {
        let n = (u16_(x, 0) as usize).min(MAX_STOPS).min((x.len() - 6) / 8);
        stops.extend((0..n).map(|k| { let t = i32_(x, 10 + 8 * k) as f64 / 65536.; (t.clamp(0., 1.), color(Some(u32_(x, 6 + 8 * k)), front), a0 + (a1 - a0) * t) }));
        stops.light_sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    if stops.len() < 2 {
        stops = vec![(0., front, a0), (1., back, a1)];
    }
    // Where the first colour is: at the start (0), at the end (100) or in between, with the
    // second one at both sides; below zero, the colours change places.
    let focus = (p.get(0x18C).unwrap_or(0) as i32).clamp(-100, 100);
    let radial = matches!(kind, 5 | 6);
    let angle = p.fixed(0x18B).unwrap_or(0.);
    let mut reverse = false;
    if radial {
        // From the edges to the centre here, and from the centre there.
        reverse = focus.abs() != 100;
    } else if focus.abs() == 100 {
        reverse = focus > 0;
    } else if focus != 0 {
        let f = focus.unsigned_abs() as f64 / 100.;
        if focus > 0 {
            stops = stops.iter().rev().map(|s| (1. - s.0, s.1, s.2)).collect();
        }
        let first: Vec<_> = stops.iter().map(|s| (s.0 * f, s.1, s.2)).collect();
        let second = stops.iter().rev().map(|s| (1. - s.0 * (1. - f), s.1, s.2));
        stops = first.into_iter().chain(second).collect();
    }
    // With a negative angle, Office starts from the other side.
    if reverse != (!radial && angle < 0.) {
        stops = stops.iter().rev().map(|s| (1. - s.0, s.1, s.2)).collect();
    }
    let mut o = String::from("<a:gradFill rotWithShape=\"1\"><a:gsLst>");
    for (t, c, a) in stops {
        let _ = write!(o, "<a:gs pos=\"{}\">{}</a:gs>", (t * 100_000.) as u32, one(c, a));
    }
    o.push_str("</a:gsLst>");
    if radial {
        o.push_str("<a:path path=\"rect\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path>");
    } else {
        // Counterclockwise from bottom to top here; clockwise from left to right there.
        let angle = (270. - angle).rem_euclid(360.);
        let _ = write!(o, "<a:lin ang=\"{}\" scaled=\"0\"/>", (angle * 60_000.) as u32);
    }
    o + "</a:gradFill>"
}

/// The dash of a line, as `a:prstDash`.
pub fn dash(kind: u32) -> String {
    let dash = match kind {
        1 => "sysDash",
        2 => "sysDot",
        3 => "sysDashDot",
        4 => "sysDashDotDot",
        5 => "dot",
        6 => "dash",
        7 => "lgDash",
        8 => "dashDot",
        9 => "lgDashDot",
        10 => "lgDashDotDot",
        _ => "",
    };
    if dash.is_empty() { String::new() } else { format!("<a:prstDash val=\"{dash}\"/>") }
}
/// Dash and, if the line is `open`, arrowheads of a line, which go after its fill in `a:ln`.
pub fn line_ends(p: &Props, open: bool) -> String {
    let mut o = String::new();
    o.push_str(&dash(p.get(0x1CE).unwrap_or(0)));
    if !open {
        return o;
    }
    for (id, name) in [(0x1D0, "headEnd"), (0x1D1, "tailEnd")] {
        if let Some(k) = p.get(id).and_then(|v| ["", "triangle", "stealth", "diamond", "oval", "arrow"].get(v as usize)).filter(|k| !k.is_empty()) {
            let _ = write!(o, "<a:{name} type=\"{k}\"/>");
        }
    }
    o
}

/// The shadow of a shape as `a:effectLst`, if it has one.
pub fn shadow(p: &Props, rgb: &dyn Fn(u32) -> Option<u32>) -> String {
    if p.flag(0x23F, 2) != Some(true) || p.get(0x200).unwrap_or(0) > 1 {
        return String::new();
    }
    let side = |id| p.get(id).map_or(25_400., |v| (v as i32 as f64).clamp(-1e7, 1e7));
    let (x, y) = (side(0x205), side(0x206));
    let angle = y.atan2(x).to_degrees().rem_euclid(360.);
    let color = p.get(0x201).and_then(rgb).unwrap_or(0x80_8080);
    let alpha = (p.fixed(0x204).unwrap_or(1.).clamp(0., 1.) * 100_000.) as u32;
    let blur = p.get(0x21C).map_or(0, |v| (v as i32).clamp(0, 10_000_000));
    format!("<a:effectLst><a:outerShdw blurRad=\"{blur}\" dist=\"{}\" dir=\"{}\" algn=\"ctr\" rotWithShape=\"0\"><a:srgbClr val=\"{color:06X}\"><a:alpha val=\"{alpha}\"/></a:srgbClr></a:outerShdw></a:effectLst>", x.hypot(y) as i64, (angle * 60_000.) as u32)
}

/// Outline of a shape: a preset one, or the free one it carries.
pub fn geometry(kind: u16, p: &Props) -> String {
    if let Some(g) = free_form(p) {
        return g;
    }
    let name = preset(kind);
    if name == "trapezoid" {
        // The one of these formats has its narrow side below, and that of DrawingML above.
        let x = p.get(0x147).map_or(5400, |v| (v as i32).clamp(0, 10_800));
        return format!("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"21600\" h=\"21600\"><a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"{x}\" y=\"21600\"/></a:lnTo><a:lnTo><a:pt x=\"{}\" y=\"21600\"/></a:lnTo><a:lnTo><a:pt x=\"21600\" y=\"0\"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>", 21_600 - x);
    }
    let mut adjust = String::new();
    // Only the shapes whose adjustment means the same in both formats.
    if let (Some(v), "roundRect" | "plus" | "octagon" | "bevel" | "foldedCorner") = (p.get(0x147), name) {
        let _ = write!(adjust, "<a:gd name=\"adj\" fmla=\"val {}\"/>", (v as i32 as i64 * 100_000 / 21_600).clamp(0, 50_000));
    }
    format!("<a:prstGeom prst=\"{name}\"><a:avLst>{adjust}</a:avLst></a:prstGeom>")
}

/// Contrast and brightness of a picture, as they go in `a:blip`.
pub fn light(contrast: Option<i64>, brightness: Option<i64>) -> String {
    // Up to the usual contrast, a part of it; beyond, what is left of its inverse.
    let c = contrast.map_or(0, |c| if c <= 65_536 { c.max(0) * 100_000 / 65_536 - 100_000 } else { 100_000 - 65_536 * 100_000 / c });
    let b = brightness.unwrap_or(0).clamp(-32_768, 32_768) * 100_000 / 32_768;
    if c == 0 && b == 0 { String::new() } else { format!("<a:lum bright=\"{b}\" contrast=\"{c}\"/>") }
}

/// Points and strokes of a free form (`pVertices` and `pSegmentInfo`), as `a:custGeom`.
fn free_form(p: &Props) -> Option<String> {
    let v = p.data(0x145);
    let (n, size) = ((u16_(v, 0) as usize).min(MAX_POINTS), u16_(v, 4));
    // 0xFFF0: pairs of 16 bits; if not, the bytes of each pair.
    let short = size == 0xFFF0 || size == 4;
    let each = if short { 4 } else { 8 };
    let n = n.min(v.len().saturating_sub(6) / each);
    if n < 2 {
        return None;
    }
    let side = |id, d: i64| p.get(id).map_or(d, |v| v as i32 as i64);
    let (x0, y0, x1, y1) = (side(0x140, 0), side(0x141, 0), side(0x142, 21_600), side(0x143, 21_600));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let point = |k: usize| {
        let i = 6 + k * each;
        let (x, y) = if short { (u16_(v, i) as i16 as i64, u16_(v, i + 2) as i16 as i64) } else { (i32_(v, i) as i64, i32_(v, i + 4) as i64) };
        format!("<a:pt x=\"{}\" y=\"{}\"/>", x - x0, y - y0)
    };
    let mut o = format!("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{}\" h=\"{}\">", x1 - x0, y1 - y0);
    let s = p.data(0x146);
    let segments = (u16_(s, 0) as usize).min(s.len().saturating_sub(6) / 2);
    let mut k = 0;
    let mut open = false;
    if segments == 0 {
        // Straight lines through all the points.
        let _ = write!(o, "<a:moveTo>{}</a:moveTo>", point(0));
        (1..n).for_each(|k| { let _ = write!(o, "<a:lnTo>{}</a:lnTo>", point(k)); });
    }
    for i in 0..segments {
        let v = u16_(s, 6 + 2 * i);
        let count = (v & 0x1FFF) as usize;
        match v >> 13 {
            2 if k < n => {
                let _ = write!(o, "<a:moveTo>{}</a:moveTo>", point(k));
                k += 1;
                open = true;
            }
            0 if open => {
                for _ in 0..count.max(1) {
                    if k < n {
                        let _ = write!(o, "<a:lnTo>{}</a:lnTo>", point(k));
                        k += 1;
                    }
                }
            }
            1 if open => {
                for _ in 0..count.max(1) {
                    if k + 3 <= n {
                        let _ = write!(o, "<a:cubicBezTo>{}{}{}</a:cubicBezTo>", point(k), point(k + 1), point(k + 2));
                        k += 3;
                    }
                }
            }
            3 if open => o.push_str("<a:close/>"),
            4 => {
                open = false;
                if k >= n {
                    break;
                }
            }
            // Arcs and marks of the editor: what follows would not match its points.
            5 if v >> 8 & 0x1F >= 0xA => {}
            5 | 6 => return None,
            _ => {}
        }
    }
    o.push_str("</a:path></a:pathLst></a:custGeom>");
    o.contains("<a:moveTo>").then_some(o)
}

/// DrawingML geometry for the OfficeArt shape type.
pub fn preset(t: u16) -> &'static str {
    match t {
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        8 => "trapezoid",
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        15 => "homePlate",
        16 => "cube",
        19 => "arc",
        20 | 32 => "line",
        21 => "plaque",
        22 => "can",
        23 => "donut",
        33 => "bentConnector2",
        34 => "bentConnector3",
        35 => "bentConnector4",
        36 => "bentConnector5",
        37 => "curvedConnector2",
        38 => "curvedConnector3",
        39 => "curvedConnector4",
        40 => "curvedConnector5",
        47 => "borderCallout1",
        53 => "ribbon",
        54 => "ribbon2",
        55 => "chevron",
        56 => "pentagon",
        57 => "noSmoking",
        58 => "star8",
        59 => "star16",
        60 => "star32",
        61 => "wedgeRectCallout",
        62 => "wedgeRoundRectCallout",
        63 => "wedgeEllipseCallout",
        64 => "wave",
        65 => "foldedCorner",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        71 => "irregularSeal1",
        72 => "irregularSeal2",
        73 => "lightningBolt",
        74 => "heart",
        76 => "quadArrow",
        77 => "leftArrowCallout",
        78 => "rightArrowCallout",
        79 => "upArrowCallout",
        80 => "downArrowCallout",
        84 => "bevel",
        85 => "leftBracket",
        86 => "rightBracket",
        87 => "leftBrace",
        88 => "rightBrace",
        89 => "leftUpArrow",
        90 => "bentUpArrow",
        91 => "bentArrow",
        92 => "star24",
        93 => "stripedRightArrow",
        94 => "notchedRightArrow",
        95 => "blockArc",
        96 => "smileyFace",
        97 => "verticalScroll",
        98 => "horizontalScroll",
        99 => "circularArrow",
        101 => "uturnArrow",
        106 => "cloudCallout",
        107 => "ellipseRibbon",
        108 => "ellipseRibbon2",
        109 => "flowChartProcess",
        110 => "flowChartDecision",
        111 => "flowChartInputOutput",
        112 => "flowChartPredefinedProcess",
        113 => "flowChartInternalStorage",
        114 => "flowChartDocument",
        115 => "flowChartMultidocument",
        116 => "flowChartTerminator",
        117 => "flowChartPreparation",
        118 => "flowChartManualInput",
        119 => "flowChartManualOperation",
        120 => "flowChartConnector",
        121 => "flowChartPunchedCard",
        122 => "flowChartPunchedTape",
        123 => "flowChartSummingJunction",
        124 => "flowChartOr",
        125 => "flowChartCollate",
        126 => "flowChartSort",
        127 => "flowChartExtract",
        128 => "flowChartMerge",
        130 => "flowChartOnlineStorage",
        131 => "flowChartMagneticTape",
        132 => "flowChartMagneticDisk",
        133 => "flowChartMagneticDrum",
        134 => "flowChartDisplay",
        135 => "flowChartDelay",
        176 => "flowChartAlternateProcess",
        177 => "flowChartOffpageConnector",
        183 => "sun",
        184 => "moon",
        185 => "bracketPair",
        186 => "bracePair",
        187 => "star4",
        188 => "doubleWave",
        _ => "rect",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(v: &[(u16, u32, &[u8])]) -> (u16, Vec<u8>) {
        let mut d = vec![];
        for (id, n, x) in v {
            let id = if x.is_empty() { *id } else { id | 0x8000 };
            d.extend(id.to_le_bytes());
            d.extend(if x.is_empty() { *n } else { x.len() as u32 }.to_le_bytes());
        }
        v.iter().for_each(|x| d.extend(x.2));
        (v.len() as u16, d)
    }

    #[test]
    fn properties_and_flags() {
        let (n, d) = opt(&[(0x181, 0xFF, &[]), (0x145, 0, &[1, 2, 3]), (0x1BF, 0x10_0000, &[]), (0x146, 0, &[4])]);
        let mut p = Props::default();
        p.read(n, &d);
        assert_eq!((p.get(0x181), p.data(0x145), p.data(0x146)), (Some(0xFF), &[1, 2, 3][..], &[4][..]));
        assert_eq!((p.flag(0x1BF, 0x10), p.flag(0x1BF, 1)), (Some(false), None));
        // Truncated data and a count that lies.
        let mut p = Props::default();
        p.read(500, &d[..20]);
        assert_eq!(p.get(0x181), Some(0xFF));
    }

    #[test]
    fn gradients() {
        let (red, yellow) = (0xFF, 0xFFFF);
        let g = |v: &[(u16, u32, &[u8])]| {
            let (n, d) = opt(v);
            let mut p = Props::default();
            p.read(n, &d);
            fill(&p, &|v| Some((v & 0xFF) << 16 | v & 0xFF00 | v >> 16 & 0xFF), 0)
        };
        let base = [(0x181, red, &[][..]), (0x183, yellow, &[])];
        assert_eq!(g(&base), "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>");
        let with = |more: &[(u16, u32, &'static [u8])]| g(&[&base[..], &[(0x180, 7, &[][..])], more].concat());
        let colors = |s: &str| s.split("val=\"").skip(1).map(|c| if c.starts_with("FF0000") { 'r' } else { 'y' }).collect::<String>();
        // From bottom to top, turned over by the focus, and with the second colour in the middle.
        let s = with(&[]);
        assert!(colors(&s) == "ry" && s.contains("ang=\"16200000\""), "{s}");
        assert_eq!(colors(&with(&[(0x18C, 100, &[])])), "yr");
        assert_eq!(colors(&with(&[(0x18C, -50i32 as u32, &[])])), "ryyr");
        let s = with(&[(0x18B, (-90i32 << 16) as u32, &[])]);
        assert!(colors(&s) == "yr" && s.contains("ang=\"0\""), "{s}");
        // The second colour as half of the first.
        assert!(g(&[(0x181, red, &[]), (0x180, 7, &[]), (0x183, 0x1080_01F0, &[])]).contains("val=\"800000\""));
    }

    #[test]
    fn free_forms() {
        let mut v: Vec<u8> = [4u16, 4, 0xFFF0].iter().flat_map(|v| v.to_le_bytes()).collect();
        v.extend([0i16, 0, 100, 0, 100, 50, 0, 50].iter().flat_map(|v| v.to_le_bytes()));
        let s: Vec<u8> = [4u16, 4, 2, 0x4000, 3, 0x6000, 0x8000].iter().flat_map(|v| v.to_le_bytes()).collect();
        let (n, mut d) = opt(&[(0x142, 100, &[]), (0x143, 50, &[]), (0x145, 0, &v), (0x146, 0, &s)]);
        for short in [false, true] {
            if short {
                // The size of the points and of the strokes without their headers.
                d[14] -= 6;
                d[20] -= 6;
            }
            let mut p = Props::default();
            p.read(n, &d);
            let g = geometry(0, &p);
            assert!(g.contains("w=\"100\" h=\"50\"") && g.matches("<a:lnTo>").count() == 3 && g.contains("<a:close/>"), "{g}");
        }
        assert_eq!(geometry(3, &Props::default()), "<a:prstGeom prst=\"ellipse\"><a:avLst></a:avLst></a:prstGeom>");
    }

    #[test]
    fn groups_are_bounded() {
        let mut d = vec![];
        for _ in 0..200 {
            let mut o = vec![0x0F, 0, 0x03, 0xF0];
            o.extend((d.len() as u32).to_le_bytes());
            o.extend(&d);
            d = o;
        }
        let mut left = 1000;
        assert!(shape(0xF003, &d[8..], 0, &mut left).is_none());
        assert!(left > 900);
    }
}
