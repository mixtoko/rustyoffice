//! What several crates need to know of the preset shapes.
use crate::xml::Node;

/// Whether a preset shape is only a line. Some boxes of the flowcharts are also called connectors.
pub fn is_line(prst: &str) -> bool {
    prst == "line" || prst.contains("Connector") && !prst.starts_with("flowChart")
}
/// Parts of the width and height that the text leaves free: left, top, right and bottom.
pub fn text_area(shape: &str) -> [f32; 4] {
    match shape {
        "ellipse" | "flowChartConnector" | "smileyFace" | "wedgeEllipseCallout" | "donut" | "cloud" | "cloudCallout" => [0.146; 4],
        "triangle" => [0.25, 0.5, 0.25, 0.],
        "rtTriangle" => [0.083, 0.583, 0.417, 0.083],
        "diamond" | "flowChartDecision" => [0.25; 4],
        "hexagon" | "octagon" => [0.1; 4],
        "star5" | "star4" | "star6" => [0.28, 0.35, 0.28, 0.25],
        "roundRect" => [0.029; 4],
        "flowChartTerminator" => [0.047, 0.146, 0.047, 0.146],
        "flowChartInputOutput" | "flowChartPreparation" => [0.2, 0., 0.2, 0.],
        "flowChartPredefinedProcess" => [0.125, 0., 0.125, 0.],
        "flowChartDocument" => [0., 0., 0., 0.198],
        "flowChartManualInput" => [0., 0.2, 0., 0.],
        "flowChartMerge" => [0.25, 0., 0.25, 0.5],
        "flowChartExtract" => [0.25, 0.5, 0.25, 0.],
        "foldedCorner" => [0., 0., 0., 0.167],
        "heart" => [0.167, 0.25, 0.167, 0.333],
        _ => [0.; 4],
    }
}

/// Where the connectors join each preset shape, as parts of its width and height: only of those
/// that do not have just the middle of their sides (up, left, down, right). Those that depend on
/// the adjust values are where the shape has them at first. The one in the middle of the right
/// triangle is a bit to the right, which is the side it is of.
const SITES: [(&str, &[(f64, f64)]); 19] = [
    ("ellipse", ROUND),
    ("flowChartConnector", ROUND),
    ("flowChartOr", ROUND),
    ("flowChartSummingJunction", ROUND),
    ("donut", ROUND),
    ("noSmoking", ROUND),
    ("smileyFace", ROUND),
    ("triangle", &[(0.5, 0.), (0.25, 0.5), (0., 1.), (0.5, 1.), (1., 1.), (0.75, 0.5)]),
    ("rtTriangle", &[(0., 0.), (0., 0.5), (0., 1.), (0.5, 1.), (1., 1.), (0.51, 0.5)]),
    ("can", &[(0.5, 0.25), (0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)]),
    ("flowChartMagneticDisk", &[(0.5, 0.333), (0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)]),
    ("flowChartMagneticDrum", &[(0.5, 0.), (0., 0.5), (0.5, 1.), (0.667, 0.5), (1., 0.5)]),
    ("cube", &[(0.625, 0.), (0.375, 0.25), (0., 0.625), (0.375, 1.), (0.75, 0.625), (1., 0.375)]),
    ("hexagon", &[(1., 0.5), (0.75, 1.), (0.25, 1.), (0., 0.5), (0.25, 0.), (0.75, 0.)]),
    ("octagon", &[(1., 0.293), (1., 0.707), (0.707, 1.), (0.293, 1.), (0., 0.707), (0., 0.293), (0.293, 0.), (0.707, 0.)]),
    ("pentagon", STAR),
    ("star5", STAR),
    ("flowChartExtract", &[(0.5, 0.), (0.25, 0.5), (0.5, 1.), (0.75, 0.5)]),
    ("flowChartMerge", &[(0.5, 0.), (0.25, 0.5), (0.5, 1.), (0.75, 0.5)]),
];
const ROUND: &[(f64, f64)] = &[(0.5, 0.), (0.1464, 0.1464), (0., 0.5), (0.1464, 0.8536), (0.5, 1.), (0.8536, 0.8536), (1., 0.5), (0.8536, 0.1464)];
const STAR: &[(f64, f64)] = &[(0.5, 0.), (0., 0.382), (0.191, 1.), (0.809, 1.), (1., 0.382)];
/// The middle of each side, in the order of a rectangle.
const SIDES: [(f64, f64); 4] = [(0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)];

/// The connection sites of a shape that has others than the middle of its four sides.
pub fn sites(prst: &str) -> Option<&'static [(f64, f64)]> {
    SITES.iter().find(|s| s.0 == prst).map(|s| s.1)
}
/// Whether a shape has just the middle of its four sides, in the order of a rectangle. The ones that are
/// neither here nor in `sites` have others.
pub fn has_four_sites(prst: &str) -> bool {
    const FOUR: [&str; 20] = [
        "rect", "roundRect", "diamond", "frame", "plaque", "foldedCorner", "flowChartProcess", "flowChartAlternateProcess", "flowChartDecision", "flowChartPredefinedProcess", "flowChartInternalStorage", "flowChartDocument", "flowChartTerminator", "flowChartPreparation",
        "flowChartManualInput", "flowChartPunchedCard", "flowChartDelay", "flowChartDisplay", "flowChartOffpageConnector", "flowChartSort",
    ];
    FOUR.contains(&prst)
}
/// The first one of the nearest: with a corner as far from two sides, the last digit of the
/// distance would choose, and it is not the same on every system.
fn nearest(list: &[(f64, f64)], p: (f64, f64)) -> usize {
    let d = |q: &(f64, f64)| (((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)) * 1e6).round() as u64;
    (0..list.len()).min_by_key(|k| d(&list[*k])).unwrap_or(0)
}
/// The side (0 up, 1 left, 2 down, 3 right) of the site `k`.
pub fn side_of_site(sites: &[(f64, f64)], k: usize) -> u8 {
    sites.get(k).map_or((k % 4) as u8, |p| nearest(&SIDES, *p) as u8)
}
/// The site in the middle of a side, or the nearest one there is.
pub fn site_of_side(sites: &[(f64, f64)], side: u8) -> usize {
    nearest(sites, SIDES[side as usize % 4])
}
/// The site at a point, if there is one there.
pub fn site_at(sites: &[(f64, f64)], p: (f64, f64)) -> Option<usize> {
    let k = nearest(sites, p);
    sites.get(k).filter(|q| (q.0 - p.0).hypot(q.1 - p.1) < 0.01).map(|_| k)
}
/// The site of the outline `new` (`None`, one that is not of the library) nearest to site `k` of `old`.
pub fn site_in(old: Option<&str>, new: Option<&str>, k: usize) -> usize {
    let of = |p: Option<&str>| p.and_then(sites).unwrap_or(&SIDES);
    let was = of(old);
    nearest(of(new), was[if k < was.len() { k } else { k % SIDES.len() }])
}
/// Whether a point is the middle of a side, or almost.
pub fn is_middle(p: (f64, f64)) -> bool {
    SIDES.iter().any(|q| (q.0 - p.0).hypot(q.1 - p.1) < 0.15)
}

/// How the corners of a line are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineJoin {
    /// In a point, if it is not longer than so many hundredths of the width of the line.
    Miter(u16),
    Round,
    Bevel,
}
/// Corners sharper than a right one are cut.
impl Default for LineJoin {
    fn default() -> LineJoin {
        LineJoin::Miter(150)
    }
}
impl LineJoin {
    /// The points of Office when nothing else is said.
    pub const SHARP: LineJoin = LineJoin::Miter(800);
    /// With points of up to so many times the width.
    pub fn miter(limit: f64) -> LineJoin {
        LineJoin::Miter((limit.clamp(1., 100.) * 100.).round() as u16)
    }
    /// What an `a:ln` says.
    pub fn read(ln: &Node) -> Option<LineJoin> {
        ln.children.iter().find_map(|c| match &*c.name {
            "round" => Some(LineJoin::Round),
            "bevel" => Some(LineJoin::Bevel),
            "miter" => Some(c.num::<f64>("lim").filter(|v| *v > 0.).map_or(LineJoin::SHARP, |v| LineJoin::miter(v / 1e5))),
            _ => None,
        })
    }
    /// That of a shape: `styled` is whether it takes its line from the theme, whose corners are sharp.
    /// Otherwise they are round.
    pub fn of_shape(ln: Option<&Node>, styled: bool) -> LineJoin {
        ln.and_then(LineJoin::read).unwrap_or(if styled { LineJoin::SHARP } else { LineJoin::Round })
    }
    /// Its place in the list of PDF: pointed, round, bevelled.
    pub fn index(self) -> usize {
        match self {
            LineJoin::Miter(_) => 0,
            LineJoin::Round => 1,
            LineJoin::Bevel => 2,
        }
    }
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

/// How thick a line of an Office shape is seen, in points. One of no width at all, which is what LibreOffice
/// gives to its shapes, is as thin as can be seen.
pub fn seen_width(w: f32, least: f32, most: f32) -> f32 {
    if w <= 0. { HAIRLINE } else { w.clamp(least, most) }
}
const HAIRLINE: f32 = 0.5;
/// The heads of a line thinner than this, in points, are as big as those of one so thick.
pub const LEAST_HEADED: f32 = 25_200. / 12_700.;

#[cfg(test)]
mod sites_tests {
    use super::*;

    #[test]
    fn sides_and_sites() {
        let e = sites("ellipse").unwrap();
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7].map(|k| side_of_site(e, k)), [0, 0, 1, 1, 2, 2, 3, 0]);
        assert_eq!([0, 1, 2, 3].map(|k| site_of_side(e, k)), [0, 2, 4, 6]);
        assert_eq!([0, 1, 2, 3].map(|k| site_of_side(sites("triangle").unwrap(), k)), [0, 1, 3, 5]);
        assert_eq!((site_at(e, (0.147, 0.146)), site_at(e, (0.3, 0.3)), side_of_site(e, 99), sites("rect")), (Some(1), None, 3, None));
        for (n, s) in SITES {
            for k in 0..4 {
                assert_eq!(side_of_site(s, site_of_side(s, k)), k, "{n} {k}");
            }
        }
    }
}
