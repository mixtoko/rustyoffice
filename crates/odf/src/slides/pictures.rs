//! Pictures that fill a shape again and again, and those used as bullets.
use ooxml::light_sort::LightSort as _;
use super::dom::{xml_escape, El};
use super::model::{Bullet, BulletSize, Emu, Fill, Kind, Paragraph, Pres, Rect, Run, Shape, Tile};
use ooxml::xml::Node;
use std::fmt::Write as _;

/// Height of a picture bullet at 100 %, as a part of the size of the letters.
const BULLET: f32 = 0.7;

/// Where the picture starts to repeat: PPTX, ODF, and its part to the right and down.
const CORNERS: [(&str, &str, f64, f64); 9] = [
    ("tl", "top-left", 0., 0.),
    ("t", "top", 0.5, 0.),
    ("tr", "top-right", 1., 0.),
    ("l", "left", 0., 0.5),
    ("ctr", "center", 0.5, 0.5),
    ("r", "right", 1., 0.5),
    ("bl", "bottom-left", 0., 1.),
    ("b", "bottom", 0.5, 1.),
    ("br", "bottom-right", 1., 1.),
];

/// How a `draw:fill="bitmap"` is repeated; `None`, stretched. `own`: size of the picture.
pub(super) fn from_odf(prop: &dyn Fn(&str) -> Option<String>, own: Option<(Emu, Emu)>) -> Option<Tile> {
    let once = match prop("style:repeat").as_deref() {
        Some("stretch") => return None,
        Some("no-repeat") => true,
        _ => false,
    };
    let side = |k: &str| prop(k).and_then(|v| super::read_odp::length(&v)).filter(|v| *v > 0);
    let size = match (side("draw:fill-image-width"), side("draw:fill-image-height"), own) {
        (Some(w), Some(h), _) => Some([w, h]),
        (w, h, Some(own)) => Some([w.unwrap_or(own.0), h.unwrap_or(own.1)]),
        _ => None,
    };
    let corner = prop("draw:fill-image-ref-point").and_then(|v| CORNERS.iter().position(|c| c.1 == v)).unwrap_or(4);
    let moved = |k: &str, side: Emu| prop(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f64>().ok()).map_or(0, |p| (p.clamp(-100., 100.) / 100. * side as f64) as Emu);
    let [w, h] = size.unwrap_or_default();
    let offset = [moved("draw:fill-image-ref-point-x", w), moved("draw:fill-image-ref-point-y", h)];
    Some(Tile { size, own: own.map(|o| [o.0, o.1]), corner: corner as u8, offset, flip: ["x", "y"].map(|k| prop("ro:flip").is_some_and(|f| f.contains(k))), once })
}

/// The upright box around a shape: pictures that fill it do not turn with it in ODF.
pub(super) fn around(b: &Rect) -> [Emu; 2] {
    let (w, h) = b.around();
    [w, h].map(|v| v.round() as Emu)
}
fn percent(v: &str) -> Option<f64> {
    v.trim().strip_suffix('%')?.trim().parse::<f64>().ok().filter(|v| (0.0..=1000.).contains(v))
}
/// Sizes that are a part of the shape, and rows or columns out of step (`draw:tile-repeat-offset`),
/// which PPTX lacks: the size in `t`, and what has to go along with the shape.
pub(super) fn parts<'a>(t: &mut Tile, b: &Rect, prop: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    let area = around(b);
    let part = ["draw:fill-image-width", "draw:fill-image-height"].map(|k| prop(k).and_then(percent).filter(|v| *v > 0.));
    for k in 0..2 {
        if let (Some(p), Some(s)) = (part[k], &mut t.size) {
            let before = std::mem::replace(&mut s[k], (area[k] as f64 * p / 100.).max(1.) as Emu);
            t.offset[k] = (t.offset[k] as f64 / before.max(1) as f64 * s[k] as f64) as Emu;
        }
    }
    let step = prop("draw:tile-repeat-offset").and_then(|v| {
        let (n, way) = v.trim().split_once(' ')?;
        Some((percent(n).filter(|n| *n > 0.)?, ["horizontal", "vertical"].into_iter().find(|w| *w == way.trim())?))
    });
    if part == [None; 2] && step.is_none() {
        return None;
    }
    let [w, h] = part.map(|p| p.unwrap_or(0.));
    let (n, way) = step.unwrap_or((0., "horizontal"));
    Some(format!("{w} {h} {n} {way}"))
}

fn flip_name(t: &Tile) -> Option<&'static str> {
    match t.flip {
        [true, true] => Some("xy"),
        [true, _] => Some("x"),
        [_, true] => Some("y"),
        _ => None,
    }
}
/// `kept`: what `parts` said of a shape that was in `b`.
pub(super) fn to_odf(t: Option<&Tile>, kept: Option<&str>, b: &Rect) -> String {
    let Some(t) = t else { return " style:repeat=\"stretch\"".into() };
    let mut o = format!(" style:repeat=\"{}\" draw:fill-image-ref-point=\"{}\"", if t.once { "no-repeat" } else { "repeat" }, CORNERS[t.corner as usize % 9].1);
    // Other programs repeat it as it is.
    if let Some(f) = flip_name(t).filter(|_| !t.once) {
        let _ = write!(o, " ro:flip=\"{f}\"");
    }
    let kept: Vec<&str> = kept.unwrap_or("").split(' ').collect();
    let number = |i: usize| kept.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0. && *v <= 1000.);
    if let (Some(n), Some(way), false) = (number(2), kept.get(3).filter(|w| matches!(**w, "horizontal" | "vertical")), t.once) {
        let _ = write!(o, " draw:tile-repeat-offset=\"{n}% {way}\"");
    }
    if let Some(s) = t.size {
        let area = around(b);
        // Only while it still is that part: the size of the shape or of the picture may have changed.
        let side = |k: usize| match number(k) {
            Some(p) if (s[k] as f64 - area[k] as f64 * p / 100.).abs() <= area[k] as f64 * 0.005 + 400. => format!("{p}%"),
            _ => format!("{:.3}cm", s[k] as f64 / 360_000.),
        };
        let _ = write!(o, " draw:fill-image-width=\"{}\" draw:fill-image-height=\"{}\"", side(0), side(1));
        // One that is repeated is the same a whole picture further.
        for (k, axis) in ["x", "y"].iter().enumerate() {
            if t.offset[k] != 0 && s[k] > 0 {
                let _ = write!(o, " draw:fill-image-ref-point-{axis}=\"{}%\"", (if t.once { t.offset[k] } else { t.offset[k] % s[k] } as f64 / s[k] as f64 * 100.).round().clamp(-100., 100.));
            }
        }
    }
    o
}

/// The `a:tile` of a fill.
pub(super) fn from_pptx(tile: &Node, own: Option<(Emu, Emu)>) -> Tile {
    let part = |k: &str| tile.num::<f64>(k).filter(|v| v.is_finite()).map_or(1., |v| (v / 100_000.).clamp(-100., 100.));
    let corner = tile.attr("algn").and_then(|a| CORNERS.iter().position(|c| c.0 == a)).unwrap_or(0) as u8;
    let moved = |k: &str| tile.num::<Emu>(k).unwrap_or(0).clamp(-100_000_000, 100_000_000);
    Tile { size: own.map(|(w, h)| [(w as f64 * part("sx").abs()) as Emu, (h as f64 * part("sy").abs()) as Emu]), own: own.map(|o| [o.0, o.1]), corner, offset: [moved("tx"), moved("ty")], flip: ["x", "y"].map(|k| tile.attr("flip").is_some_and(|f| f.contains(k))), once: false }
}

/// Whether it is repeated as a pattern is (`render::pattern::TILE`).
pub(super) fn of_pattern(t: &Tile) -> bool {
    let half = |k: usize| t.size.zip(t.own).is_some_and(|(s, o)| (s[k] - o[k] / 2).abs() < 2_000);
    !t.once && t.corner == 0 && t.offset == [0; 2] && t.flip == [false; 2] && half(0) && half(1)
}

/// A picture that does not fill all of its shape, by the room left at each side (`a:fillRect`).
pub(super) fn once(rect: &Node, area: [Emu; 2]) -> Option<Tile> {
    let r = |k: &str| rect.num::<f64>(k).filter(|v| v.is_finite()).unwrap_or(0.).clamp(-1e7, 99_000.) / 100_000.;
    let sides = [(r("l"), r("r")), (r("t"), r("b"))];
    if sides.iter().all(|s| s.0.abs() < 0.001 && s.1.abs() < 0.001) || area[0] <= 0 || area[1] <= 0 {
        return None;
    }
    let (mut size, mut offset, mut corner) = ([0; 2], [0; 2], 0);
    for (k, (a, b)) in sides.into_iter().enumerate() {
        let room = a + b;
        // The nearest of the start, the middle and the end, and how far from there.
        let near = if room.abs() < 1e-6 { 1. } else { (a / room * 2.).round().clamp(0., 2.) };
        corner += near as u8 * [1, 3][k];
        size[k] = ((1. - room) * area[k] as f64) as Emu;
        offset[k] = ((a - room * near / 2.) * area[k] as f64) as Emu;
    }
    (size[0] > 0 && size[1] > 0).then_some(Tile { size: Some(size), own: None, corner, offset, flip: [false; 2], once: true })
}

/// What goes after the `a:blip` of a fill. `area`: the size of what it fills.
pub(crate) fn to_pptx(t: Option<&Tile>, area: Option<[Emu; 2]>) -> String {
    let whole = || "<a:stretch><a:fillRect/></a:stretch>".to_string();
    let Some(t) = t else { return whole() };
    let corner = CORNERS[t.corner as usize % 9];
    if t.once {
        // Once is said by the room left at each side.
        let (Some(s), Some(area)) = (t.size, area.filter(|a| a[0] > 0 && a[1] > 0)) else { return whole() };
        let side = |k: usize, part: f64| {
            let room = (area[k] - s[k]) as f64;
            let start = room * part + t.offset[k] as f64;
            [start, room - start].map(|v| (v / area[k] as f64 * 100_000.).clamp(-1e7, 99_000.) as i64)
        };
        let ([l, r], [t, b]) = (side(0, corner.2), side(1, corner.3));
        return format!("<a:stretch><a:fillRect l=\"{l}\" t=\"{t}\" r=\"{r}\" b=\"{b}\"/></a:stretch>");
    }
    let scale = |k: usize| match (t.size, t.own) {
        (Some(s), Some(o)) if o[k] > 0 => (s[k] as f64 / o[k] as f64 * 100_000.).round().clamp(1., 1e7) as i64,
        _ => 100_000,
    };
    format!("<a:tile tx=\"{}\" ty=\"{}\" sx=\"{}\" sy=\"{}\" flip=\"{}\" algn=\"{}\"/>", t.offset[0], t.offset[1], scale(0), scale(1), flip_name(t).unwrap_or("none"), corner.0)
}

impl BulletSize {
    /// `a:buSzPct` or `a:buSzPts` in the properties of a paragraph.
    pub(super) fn from_pptx(p: &Node) -> Option<BulletSize> {
        let v = |k: &str| p.child(k).and_then(|x| x.num::<f32>("val")).filter(|v| v.is_finite());
        v("buSzPct").map(|v| BulletSize::Part(v / 100_000.)).or_else(|| v("buSzPts").map(|v| BulletSize::Points((v / 100.).clamp(1., 4000.))))
    }
    pub(super) fn pptx(self) -> String {
        match self {
            BulletSize::Part(s) => format!("<a:buSzPct val=\"{}\"/>", (s * 100_000.).round().clamp(25_000., 400_000.) as i64),
            BulletSize::Points(s) => format!("<a:buSzPts val=\"{}\"/>", (s * 100.).round() as i64),
        }
    }
    /// As a part of letters of `size` points.
    pub(super) fn part(self, size: f32) -> f32 {
        match self {
            BulletSize::Part(s) => s,
            BulletSize::Points(s) => (s / size.max(1.)).clamp(0.25, 4.),
        }
    }
    /// ODF only has parts of the letters: the points, in an attribute that others skip.
    pub(super) fn odf_own(self) -> String {
        if let BulletSize::Points(s) = self { format!(" ro:size=\"{s}pt\"") } else { String::new() }
    }
    pub(super) fn from_odf_own(v: Option<&str>) -> Option<BulletSize> {
        v?.strip_suffix("pt")?.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| BulletSize::Points(v.clamp(1., 4000.)))
    }
}

/// `text:list-level-style-image`: the picture and how high it is.
pub(super) fn bullet_height(level: &El) -> Option<Emu> {
    level.child("style:list-level-properties").and_then(|p| p.attr("fo:height")).and_then(super::read_odp::length).filter(|h| *h > 0)
}
/// Size of the letters that a bullet goes with.
fn letters(p: &Paragraph) -> f32 {
    p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.size } else { None }).or(p.end.size).unwrap_or(18.).max(1.)
}
/// A picture bullet in PPTX; `rid` is that of its picture.
pub(super) fn bullet_pptx(b: &Bullet, letters_size: Option<f32>, p: &Paragraph, rid: &str) -> String {
    let Bullet::Image { height, size, .. } = b else { return String::new() };
    let part = size.map(|s| s.part(letters_size.unwrap_or_else(|| letters(p)))).or(height.map(|h| h as f32 / 12_700. / (letters_size.unwrap_or_else(|| letters(p)) * BULLET)));
    let size = part.map(|s| size.unwrap_or(BulletSize::Part(s)).pptx()).unwrap_or_default();
    format!("{size}<a:buBlip><a:blip r:embed=\"{}\"/></a:buBlip>", xml_escape(rid))
}
/// The size of a picture bullet in ODF. `own`: that of the picture.
pub(super) fn bullet_odf(height: Option<Emu>, size: Option<BulletSize>, letters_size: Option<f32>, own: Option<(Emu, Emu)>) -> String {
    let h = height.unwrap_or_else(|| (letters_size.unwrap_or(18.) * BULLET * size.map_or(1., |s| s.part(letters_size.unwrap_or(18.))) * 12_700.) as Emu);
    let w = own.filter(|o| o.1 > 0).map_or(h, |o| (h as f64 * (o.0 as f64 / o.1 as f64).clamp(0.05, 20.)) as Emu);
    let cm = |v: Emu| format!("{:.3}cm", v as f64 / 360_000.);
    let own = if let Some(s @ BulletSize::Points(_)) = size { s.odf_own() } else { String::new() };
    format!("{own} style:vertical-pos=\"middle\" style:vertical-rel=\"line\" fo:width=\"{}\" fo:height=\"{}\"", cm(w), cm(h))
}

/// Media of the presentation that are bullets.
pub(super) fn bullets(p: &Pres) -> Vec<usize> {
    fn of(v: &[Paragraph], o: &mut Vec<usize>) {
        o.extend(v.iter().filter_map(|p| if let Some(Bullet::Image { middle, .. }) = &p.bullet { Some(*middle) } else { None }));
    }
    fn shapes(v: &[Shape], o: &mut Vec<usize>) {
        for f in v {
            of(f.text.as_ref().map_or(&[], |t| &t.paragraphs), o);
            match &f.kind {
                Kind::Group(h) => shapes(h, o),
                Kind::Table(t) => t.rows.iter().flat_map(|r| &r.1).for_each(|c| of(&c.body.paragraphs, o)),
                _ => {}
            }
        }
    }
    let mut o = vec![];
    p.slides.iter().for_each(|s| shapes(&s.shapes, &mut o));
    for m in &p.masters {
        shapes(&m.shapes, &mut o);
        of(&m.body, &mut o);
        of(&[m.title.clone(), m.subtitle.clone(), m.other.clone()], &mut o);
    }
    o.light_sort();
    o.dedup();
    o
}

/// Leaves in the picture bullets of a part the part of their picture: what inherits them does
/// not know whose relationships they are.
pub(super) fn name_bullets(n: &mut Node, target: &dyn Fn(&str) -> Option<String>) {
    if n.is("buBlip") {
        n.text = n.child("blip").and_then(ooxml::outside::named).and_then(target).unwrap_or_default();
        return;
    }
    n.children.iter_mut().for_each(|h| name_bullets(h, target));
}

/// Whether some picture cut to an outline will be a rectangle in other programs.
pub(super) fn some_rectangle(p: &Pres) -> bool {
    super::write_odp::every(p).any(|f| f.look.outline.as_ref().is_some_and(|o| o.0 != "rect") && cut_to_shape(f).is_none())
}
/// A picture cut to an outline, as ODF can say it: the shape, filled with the picture. A frame is always a
/// rectangle there. Not when something would be lost: what is cropped or recoloured, mirrored, turned (LibreOffice
/// does not turn what fills a shape), or more than a picture.
pub(super) fn cut_to_shape(f: &Shape) -> Option<Shape> {
    let Kind::Image { middle, clip } = &f.kind else { return None };
    let (prst, aj) = f.look.outline.as_ref().filter(|o| o.0 != "rect")?;
    let plain = ooxml::picture::Look { alpha: 1., ..f.look.seen.clone() }.is_plain() && *clip == [0.; 4] && !f.bbox.fh && !f.bbox.fv && f.bbox.rot == 0.;
    let only = f.clip.is_none() && f.object.is_none() && f.map.is_none() && f.fill.is_none() && f.placeholder.is_none();
    let told = [super::extras::TINT, super::extras::LEANS].iter().any(|k| super::extras::get(&f.extras, k).is_some());
    if !plain || !only || told {
        return None;
    }
    let mut cut = f.clone();
    cut.fill = Some(Fill::Image { middle: *middle, tile: None, alpha: f.look.seen.alpha });
    cut.kind = Kind::Geom { prst: prst.clone(), aj: aj.clone() };
    cut.look.outline = None;
    cut.look.seen = Default::default();
    Some(cut)
}
