//! Text along the outline of its shape, as LibreOffice draws it: what `odf::slides::curved` keeps.
use ooxml::xml::Node;
use render::fontwork::{Along, Cast, Stand};
use render::geometry::GeomPath;

type Path = (Vec<(f32, f32)>, bool);

/// How the text of a shape goes, and what is drawn with it.
pub(crate) struct Curved {
    pub how: Along,
    pub paths: Vec<Path>,
    /// Only the text is seen.
    pub hides: bool,
    /// The letters have the line of the shape.
    pub outline: bool,
    /// The colour and the opacity of the shadow of its letters.
    pub shadow: (u32, f32),
}
/// Whether the text of this shape goes along its outline.
pub(crate) fn is_curved(s: &Node) -> bool {
    said(s).is_some()
}
fn said(s: &Node) -> Option<&str> {
    let warp = s.path(&["txBody", "bodyPr", "prstTxWarp"]);
    crate::layers::odf_ext(s)?
        .attr("curved")
        .filter(|v| warp.is_none() && v.starts_with("style="))
}
/// Of a shape with these paths, already in their place.
pub(crate) fn read(s: &Node, paths: &[GeomPath]) -> Option<Curved> {
    let v = said(s)?;
    let get = |k: &str| {
        v.split(';')
            .filter_map(|p| p.split_once('='))
            .find(|p| p.0 == k)
            .map(|p| p.1)
    };
    let far = |k: &str| {
        get(k)
            .and_then(|v| v.parse::<f32>().ok())
            .map_or(0., |v| (v / 12_700.).clamp(-10_000., 10_000.))
    };
    let on = |k: &str| get(k) == Some("true");
    let stand = match get("style")? {
        "upright" => Stand::Upright,
        "slant-x" => Stand::SlantX,
        "slant-y" => Stand::SlantY,
        _ => Stand::Turned,
    };
    let align = match get("adjust") {
        Some("left") => Some(0.),
        Some("right") => Some(1.),
        Some("autosize") => None,
        _ => Some(0.5),
    };
    let prst = s.path(&["spPr", "prstGeom"]).and_then(|g| g.attr("prst"));
    let mut paths: Vec<Path> = paths
        .iter()
        .filter(|p| p.line)
        .flat_map(|p| p.contours.iter().cloned())
        .filter(|c| c.0.len() > 1)
        .collect();
    if let (Some("rect" | "roundRect" | "ellipse"), [path]) = (prst, &mut paths[..]) {
        from_below(&mut path.0, prst != Some("roundRect"));
    }
    if on("mirror") {
        paths.iter_mut().for_each(|p| {
            p.0.reverse();
            // A closed one begins where it did.
            if p.1 {
                p.0.rotate_right(1);
            }
        });
    }
    let color = get("shadow-color")
        .and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok())
        .map_or(0xC0C0C0, |c| c & 0xFFFFFF);
    let clear = get("shadow-transparence")
        .and_then(|v| v.trim_end_matches('%').parse::<f32>().ok())
        .map_or(0., |v| (v / 100.).clamp(0., 1.));
    let (x, y) = (far("shadow-offset-x"), far("shadow-offset-y"));
    let shadow = match get("shadow") {
        Some("slant") => Some(Cast::Moved(x, y)),
        // Those lengths are then tenths of a degree and percentages, written as hundredths of a millimetre.
        Some("none") => Some(Cast::Slanted {
            lean: (x * 2540. / 72. / 10.).to_radians().sin(),
            scale: y * 2540. / 72. / 100.,
        }),
        _ => None,
    };
    Some(Curved {
        how: Along {
            stand,
            align,
            start: far("start"),
            distance: far("distance"),
            shadow,
        },
        paths,
        hides: on("hide-form"),
        outline: on("outline"),
        shadow: (color, 1. - clear),
    })
}
/// Those of these shapes begin in the middle of their lower side, and go to the left or to the right.
fn from_below(p: &mut Vec<(f32, f32)>, left: bool) {
    if p.len() > 2 && p[0] == p[p.len() - 1] {
        p.pop();
    }
    let (n, b) = (
        p.len(),
        p.iter().fold([f32::MAX, f32::MIN, f32::MIN], |b, p| {
            [b[0].min(p.0), b[1].max(p.0), b[2].max(p.1)]
        }),
    );
    // Clockwise, with y downwards, it goes to the left there.
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    if (area > 0.) != left {
        p.reverse();
    }
    let x = (b[0] + b[1]) / 2.;
    let low = |i: usize| {
        let (a, c) = (p[i], p[(i + 1) % n]);
        (a.0 - x) * (c.0 - x) <= 0.
            && a.0 != c.0
            && a.1.max(c.1) > b[2] - (b[2] * 1e-4).abs().max(0.5)
    };
    if let Some(i) = (0..n).find(|i| low(*i)) {
        let (a, c) = (p[i], p[(i + 1) % n]);
        let middle = (x, a.1 + (c.1 - a.1) * (x - a.0) / (c.0 - a.0));
        p.rotate_left((i + 1) % n);
        p.insert(0, middle);
    }
}
