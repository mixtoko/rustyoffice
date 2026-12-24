//! Redaction of finished pages: what is in some areas of a page is taken out of it, not covered.
//!
//! The pages are the only thing the PDF is made from, so what is not in their orders is not in the
//! file. For each area the letters go, the outlines are cut around it, the pixels of the pictures
//! become black and the links are left out; then a black box is drawn there. `check` looks at the
//! result without sharing any code with what made it, and a page that does not pass goes as a
//! picture of what is left of it.
//!
//! What is written depends only on the areas and on what is outside them: two pages that only
//! differ under a mark give the same file. The lines of text that go by an area are laid out again
//! (`line`), so that their spaces do not measure what is gone. What cannot be hidden is where the
//! text that follows on the same line begins, which is rounded to points, and where the lines break.
mod check;
mod cut;
mod dress;
mod letters;
mod line;
mod pictures;
#[cfg(test)]
mod tests;
pub use letters::{find, Found};
pub use pictures::{said, Pictures};

use ooxml::light_sort::LightSort as _;
use document::redact::Secrets;
use layout::Page;
use letters::{box_of, Ink};
use render::figure::color_at;
use render::fonts::Glyph;
use render::{metafile, Canvas, Command, Figure, Fonts, Paint, Painter, Shape};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// Left, top, right and bottom, in points of the page.
pub type Area = [f32; 4];

/// Pixels per point of a page that goes as a picture: 200 per inch.
const PAGE_DETAIL: f32 = 200. / 72.;
const MAX_PAGE_PIXELS: f32 = 40_000_000.;
/// Coordinates beyond this are written as another number in the PDF.
const FAR: f32 = 900_000.;
/// With more points than these on a page nobody cuts anything: it goes as a picture.
const MAX_POINTS: usize = 3_000_000;
const MAX_AREAS: usize = 5_000;
/// Pieces of something opaque overlap this much, so that no line is seen between them.
const OVERLAP: f32 = 0.3;
/// Out of the page by more than this, nothing is kept: a background may go a little over the edge.
const OUTSIDE: f32 = 2.;

/// What was done.
#[derive(Default)]
pub struct Outcome {
    /// Areas covered.
    pub covered: usize,
    /// Pages that went as a picture because something in them could not be taken out for certain.
    pub doubtful: Vec<usize>,
    /// Pictures still seen, at least in part: nobody has read what they show.
    pub pictures: usize,
    /// Lines, and links, that still say something of what was covered.
    pub still: usize,
    /// What was covered, to look for it in the title and in the name of the file.
    pub secrets: Secrets,
}

impl Outcome {
    /// Leaves in the options only what says nothing of what was covered: what is not on the pages
    /// is not looked at area by area, so it does not go, and nor do a title or an author that say it.
    pub fn only_pages(&self, o: &mut crate::Options) {
        let safe = |s: &str| if self.secrets.touch(s) { String::new() } else { s.to_string() };
        *o = crate::Options { title: safe(&o.title), author: safe(&o.author), links: o.links, images: o.images, created: o.created, grey: o.grey, archive: o.archive, lock: o.lock.take(), only_seen: true, ..Default::default() };
    }
}

/// Something on the page that cannot be cut for certain.
struct Doubt;

/// Takes what is in `areas` (those of each page) out of the pages, and all that a page has besides
/// what is drawn. With `whole`, every page with areas goes as a picture. `None` if cancelled.
pub fn redact(pages: &mut [Page], areas: &[Vec<Area>], whole: bool, cancel: &AtomicBool) -> Option<Outcome> {
    let mut o = Outcome::default();
    let mut ink = Ink::default();
    let mut fonts: Option<Box<Fonts>> = None;
    let none = vec![];
    let of = |i: usize| areas.get(i).unwrap_or(&none);
    // Where the links that are covered lead to.
    let mut targets: std::collections::HashSet<Arc<str>> = Default::default();
    let mut left = render::tiles::MOST_POINTS;
    for (i, p) in pages.iter_mut().enumerate() {
        render::for_paper(&mut p.commands);
        // Each copy of a picture is cut on its own.
        render::tiles::apart(&mut p.commands, &mut left);
        if of(i).is_empty() {
            continue;
        }
        targets.extend(p.links.iter().filter(|l| of(i).iter().any(|a| meets(bbox(l), *a))).map(|l| l.target.clone()));
    }
    o.secrets = secrets(pages, areas);
    let nothing = Secrets::default();
    let mut pictures = Pictures::new(&nothing);
    let mut painter = Painter::default();
    for (i, p) in pages.iter_mut().enumerate() {
        if cancel.load(Relaxed) {
            return None;
        }
        let areas = tidy(p, of(i));
        o.covered += of(i).len();
        let mut links = std::mem::take(&mut p.links);
        // Those that are turned, by the box they are in.
        links.iter_mut().for_each(|l| (l.bbox, l.turn) = (l.around(), 0.));
        links.retain(|l| {
            let b = bbox(l);
            b.iter().all(|v| v.is_finite()) && !areas.iter().any(|a| meets(b, *a)) && !targets.contains(&l.target) && !o.secrets.touch_link(&l.target)
        });
        let mut commands = std::mem::take(&mut p.commands);
        if !areas.is_empty() {
            dress::take_off(&mut commands, &areas, [0., 0., p.width, p.height], &mut ink);
        }
        // Those drawn as figures that say it too, in another place.
        o.still += as_figures(&p.texts).filter(|t| !areas.iter().any(|a| meets(t.0, *a)) && t.1.lines().any(|l| o.secrets.are_in(l))).count();
        // Only what is drawn: no texts apart, comments, notes, names or tables.
        *p = Page { width: p.width, height: p.height, links, ..Default::default() };
        let mut done = Ok(());
        let boxes = clean(p, commands.clone(), &areas, &mut ink, &mut fonts, cancel).unwrap_or_else(|_| {
            // From here on only its pixels count; but its lines are laid out again too.
            done = Err(Doubt);
            let (mut o, mut boxes) = (vec![], vec![]);
            for c in commands {
                let b = drawn_in(&c).unwrap_or_default();
                match c {
                    Command::Text { .. } if sane(&c) && !cancel.load(Relaxed) => text(&c, [0., 0., p.width, p.height], &areas, &mut ink, &mut o),
                    c => o.push(c),
                }
                boxes.resize(o.len(), b);
            }
            p.commands = o;
            boxes
        });
        if !areas.is_empty() && line::settle(&mut p.commands, &boxes, &mut p.links, &areas, cancel).is_err() {
            done = Err(Doubt);
        }
        if cancel.load(Relaxed) {
            return None;
        }
        if done.is_ok() && !areas.is_empty() && check::leaks(p, &areas) {
            done = Err(Doubt);
        }
        if done.is_ok() {
            // What the pictures have out of sight, and what cameras and editors write in them.
            pictures.clean(p);
        }
        if !areas.is_empty() {
            if done.is_err() {
                // The pixels of the areas are painted black.
                o.doubtful.push(i);
            }
            if done.is_err() || whole {
                as_picture(p, &areas, &mut painter);
            } else {
                p.commands.extend(areas.iter().map(|a| Command::Rect { x: a[0], y: a[1], w: a[2] - a[0], h: a[3] - a[1], color: 0 }));
            }
        }
        o.still += letters::lines_with(&p.commands, &o.secrets, &mut ink);
    }
    o.pictures = pictures.seen();
    Some(o)
}

/// What is written under the areas.
pub fn secrets(pages: &[Page], areas: &[Vec<Area>]) -> Secrets {
    let (mut ink, mut fonts, mut covered) = (Ink::default(), None, vec![]);
    for (p, v) in pages.iter().zip(areas).filter(|x| !x.1.is_empty()) {
        // Also what the vector pictures say: they go as pixels.
        let drawn = metafile::expand(&p.commands, &mut fonts);
        let v = tidy(p, v);
        covered.extend(letters::covered(drawn.as_deref().unwrap_or(&p.commands), &v, &mut ink));
        // All that a text drawn as figures says, as it is not known which of its letters are under them.
        covered.extend(as_figures(&p.texts).filter(|t| v.iter().any(|a| meets(t.0, *a))).flat_map(|t| t.1.lines().map(|l| l.trim().to_string()).collect::<Vec<_>>()));
    }
    Secrets::new(covered.iter().map(|s| s.as_str()))
}
/// Where each text drawn as figures (`layout::DRAWN`) is, and what it says.
pub fn as_figures(texts: &[layout::PageText]) -> impl Iterator<Item = (Area, String)> + '_ {
    let of = |t: &layout::PageText| [t.x, t.y, t.x + t.w, t.y + t.h];
    texts.chunk_by(move |a, b| a.turn == b.turn && of(a) == of(b)).filter(|v| v[0].turn == layout::DRAWN).map(move |v| {
        let said = v.iter().flat_map(|t| [&*t.shape.text, if t.following == layout::After::Nothing { "" } else { "\n" }]).collect();
        (of(&v[0]), said)
    })
}
/// The areas inside the page, in an order of their own. One that is not a number is the whole page.
fn tidy(p: &Page, v: &[Area]) -> Vec<Area> {
    let all = [0., 0., p.width, p.height];
    let mut o: Vec<Area> = v
        .iter()
        .map(|a| if a.iter().all(|v| v.is_finite()) { [a[0].min(a[2]).max(0.), a[1].min(a[3]).max(0.), a[0].max(a[2]).min(p.width), a[1].max(a[3]).min(p.height)] } else { all })
        // To hundredths, as they are written.
        .map(|a| [(a[0] * 100.).floor() / 100., (a[1] * 100.).floor() / 100., (a[2] * 100.).ceil() / 100., (a[3] * 100.).ceil() / 100.])
        .filter(|a| a[2] > a[0] && a[3] > a[1])
        .collect();
    if o.len() > MAX_AREAS {
        return vec![all];
    }
    o.light_sort_by(|a, b| a.iter().zip(b).map(|(a, b)| a.total_cmp(b)).find(|c| c.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
    o.dedup();
    o
}
fn bbox(l: &layout::PageLink) -> Area {
    let [x, y, w, h] = l.around();
    [x, y, x + w, y + h]
}
fn meets(a: Area, b: Area) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// Puts in `p` what is left of `commands`. On doubt, it leaves it as it was.
fn clean(p: &mut Page, commands: Vec<Command>, areas: &[Area], ink: &mut Ink, fonts: &mut Option<Box<Fonts>>, cancel: &AtomicBool) -> Result<Vec<Area>, Doubt> {
    let mut o: Vec<Command> = Vec::with_capacity(commands.len() + 8);
    let page = [0., 0., p.width, p.height];
    // What is drawn out of the page is not seen either, and it would be in the file.
    let out = |k: f32| [[-FAR, -FAR, FAR, -k], [-FAR, p.height + k, FAR, FAR], [-FAR, -FAR, -k, FAR], [p.width + k, -FAR, FAR, FAR]];
    let wide: Vec<Area> = areas.iter().map(|a| beyond(*a, page)).collect();
    let cut_at: Vec<Area> = if areas.is_empty() { vec![] } else { wide.iter().copied().chain(out(OUTSIDE)).collect() };
    let mut clips: Vec<Area> = vec![];
    // The box each piece was cut from.
    let mut boxes: Vec<Area> = vec![];
    let mut from = Area::default();
    for mut c in commands {
        boxes.resize(o.len(), from);
        let clip = clips.last().copied().unwrap_or(page);
        if !sane(&c) || cancel.load(Relaxed) {
            return Err(Doubt);
        }
        from = drawn_in(&c).unwrap_or_default();
        if !areas.is_empty() && drawn_in(&c).is_some_and(|b| !meets(b, page)) {
            continue;
        }
        match &mut c {
            Command::Clip { x, y, w, h } => {
                let r = [*x, *y, *x + w.max(0.), *y + h.max(0.)];
                clips.push([clip[0].max(r[0]), clip[1].max(r[1]), clip[2].min(r[2]), clip[3].min(r[3])]);
                let r = clip_outside(r, areas);
                o.push(Command::Clip { x: r[0], y: r[1], w: r[2] - r[0], h: r[3] - r[1] });
            }
            Command::EndClip => {
                if clips.pop().is_some() {
                    if matches!(o.last(), Some(Command::Clip { .. })) {
                        o.pop();
                    } else {
                        o.push(c);
                    }
                }
            }
            Command::ScreenOnly(_) => {}
            Command::Text { .. } => text(&c, clip, &wide, ink, &mut o),
            Command::Image { x, y, w, h, data, clip: crop } => {
                if *w <= 0. || *h <= 0. {
                    continue;
                }
                let r = [*x, *y, *x + *w, *y + *h];
                if inside(r, &cut_at) {
                    continue;
                }
                pictures::black_out(data, crop, [*w, 0., 0., *h, *x, *y], areas, fonts);
                o.push(c);
            }
            Command::Rect { x, y, w, h, color } => rect([*x, *y, *w, *h], &cut_at, true, &mut o, &|[x, y, w, h]| Command::Rect { x, y, w, h, color: *color }),
            Command::Overlay { x, y, w, h, color, alpha } => rect([*x, *y, *w, *h], &cut_at, *alpha >= 1., &mut o, &|[x, y, w, h]| Command::Overlay { x, y, w, h, color: *color, alpha: *alpha }),
            Command::Line { x0, y0, x1, y1, thickness, color, dash } => {
                for v in cut::strokes(&[(vec![(*x0, *y0), (*x1, *y1)], false)], &cut_at, thickness.max(0.25) / 2.) {
                    if let [a, b] = v.0[..] {
                        o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: *thickness, color: *color, dash: *dash });
                    }
                }
            }
            Command::Polygon { points, color } => {
                let whole = [(std::mem::take(points), true)];
                if !cut::fill_meets(&whole, &cut_at) {
                    let [(points, _)] = whole;
                    o.push(Command::Polygon { points, color: *color });
                    continue;
                }
                // Several outlines in one piece cannot be plain polygons.
                for contours in cut::fills(&whole, &cut_at, OVERLAP) {
                    o.push(Command::Figure(Box::new(Figure { contours, fill: Some(Paint::Solid(*color, 1.)), stroke: None })));
                }
            }
            Command::Figure(g) => figure(g, page, areas, &cut_at, fonts, &mut o),
        }
        if o.len() > MAX_POINTS {
            return Err(Doubt);
        }
    }
    boxes.resize(o.len(), from);
    clips.iter().for_each(|_| o.push(Command::EndClip));
    let points: usize = o.iter().map(|c| if let Command::Figure(g) = c { g.contours.iter().map(|c| c.0.len()).sum() } else { 1 }).sum();
    if points > MAX_POINTS {
        return Err(Doubt);
    }
    p.commands = o;
    Ok(boxes)
}
/// An area at the edge of the page, also over what goes out of it there.
fn beyond(a: Area, page: Area) -> Area {
    [if a[0] <= page[0] { -FAR } else { a[0] }, if a[1] <= page[1] { -FAR } else { a[1] }, if a[2] >= page[2] { FAR } else { a[2] }, if a[3] >= page[3] { FAR } else { a[3] }]
}
/// The box of a drawing, a little wider than none.
fn drawn_in(c: &Command) -> Option<Area> {
    let around = |v: &mut dyn Iterator<Item = (f32, f32)>, half: f32| {
        let b = v.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        [b[0] - half, b[1] - half, b[2] + half, b[3] + half]
    };
    Some(match c {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } => around(&mut [(*x, *y), (x + w, y + h)].into_iter(), 0.01),
        Command::Line { x0, y0, x1, y1, thickness, .. } => around(&mut [(*x0, *y0), (*x1, *y1)].into_iter(), thickness.max(0.25) / 2.),
        Command::Polygon { points, .. } => around(&mut points.iter().copied(), 0.01),
        Command::Figure(g) => around(&mut g.contours.iter().flat_map(|c| c.0.iter().copied()), g.stroke.as_ref().map_or(0.01, |s| s.thickness.max(0.25) / 2.)),
        _ => return None,
    })
}
/// Whether everything it says is a number that the PDF writes as it is.
fn sane(c: &Command) -> bool {
    let ok = |v: &[f32]| v.iter().all(|x| x.abs() < FAR);
    match c {
        Command::Rect { x, y, w, h, .. } | Command::Clip { x, y, w, h } => ok(&[*x, *y, *w, *h]),
        Command::Overlay { x, y, w, h, alpha, .. } => ok(&[*x, *y, *w, *h, *alpha]),
        Command::Image { x, y, w, h, clip, .. } => ok(&[*x, *y, *w, *h]) && ok(clip),
        Command::Line { x0, y0, x1, y1, thickness, .. } => ok(&[*x0, *y0, *x1, *y1, *thickness]),
        Command::Polygon { points, .. } => points.iter().all(|p| ok(&[p.0, p.1])),
        Command::Text { x, y, size, shape, rotation, .. } => ok(&[*x, *y, *size, *rotation]) && shape.glyphs.iter().all(|g| ok(&[g.x * size, g.y * size, g.advance * size]) && (g.face as usize) < shape.faces.len()),
        Command::Figure(g) => {
            g.contours.iter().all(|c| c.0.iter().all(|p| ok(&[p.0, p.1])))
                && g.stroke.as_ref().is_none_or(|s| ok(&[s.thickness, s.alpha]))
                && match &g.fill {
                    Some(Paint::Image { m, clip, alpha, .. }) => ok(m) && ok(clip) && ok(&[*alpha]),
                    Some(Paint::Linear { a, b, stops }) => ok(&[a.0, a.1, b.0, b.1]) && stops.iter().all(|s| ok(&[s.0, s.2])),
                    Some(Paint::Radial { center, radio, stops }) => ok(&[center.0, center.1, *radio]) && stops.iter().all(|s| ok(&[s.0, s.2])),
                    Some(Paint::Oval { m, stops }) => ok(m) && stops.iter().all(|s| ok(&[s.0, s.2])),
                    Some(Paint::Rectangular { m, focus, stops }) => ok(m) && ok(focus) && stops.iter().all(|s| ok(&[s.0, s.2])),
                    None | Some(Paint::Solid(..)) => true,
                    // They were set apart before.
                    Some(Paint::Tiled(_)) => false,
                }
        }
        Command::EndClip | Command::ScreenOnly(_) => true,
    }
}
/// Whether one of the areas has all of it.
fn inside(r: Area, areas: &[Area]) -> bool {
    areas.iter().any(|a| r[0] >= a[0] && r[1] >= a[1] && r[2] <= a[2] && r[3] <= a[3])
}
/// An edge of a clip that is seen nowhere says where something ended: it goes to the edge of the area.
fn clip_outside(mut r: Area, areas: &[Area]) -> Area {
    for a in areas {
        for k in 0..2 {
            let q = 1 - k;
            // The whole edge is under the area.
            if a[q] <= r[q] && a[q + 2] >= r[q + 2] {
                if r[k] > a[k] && r[k] < a[k + 2] {
                    r[k] = a[k];
                }
                if r[k + 2] > a[k] && r[k + 2] < a[k + 2] {
                    r[k + 2] = a[k + 2];
                }
            }
        }
    }
    r
}
fn rect([x, y, w, h]: [f32; 4], areas: &[Area], opaque: bool, o: &mut Vec<Command>, make: &dyn Fn([f32; 4]) -> Command) {
    let whole = [x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)];
    let v = cut::rects(whole, areas, if opaque { OVERLAP } else { 0. });
    if v[..] == [whole] {
        return o.push(make([x, y, w, h]));
    }
    o.extend(v.into_iter().map(|r| make([r[0], r[1], r[2] - r[0], r[3] - r[1]])));
}
fn figure(g: &mut Figure, page: Area, areas: &[Area], cut_at: &[Area], fonts: &mut Option<Box<Fonts>>, o: &mut Vec<Command>) {
    let half = g.stroke.as_ref().map(|s| s.thickness.max(0.25) / 2.);
    let filled = g.fill.is_some() && cut::fill_meets(&g.contours, cut_at);
    let stroked = half.is_some_and(|h| cut::stroke_meets(&g.contours, cut_at, h));
    let picture = |fill: &mut Option<Paint>, fonts: &mut Option<Box<Fonts>>| {
        if let Some(Paint::Image { data, clip, m, .. }) = fill {
            pictures::black_out(data, clip, *m, areas, fonts);
        }
    };
    if !filled && !stroked {
        // The picture that fills it may still have something there, out of its outline.
        picture(&mut g.fill, fonts);
        return o.push(Command::Figure(Box::new(std::mem::take(g))));
    }
    if let Some(mut fill) = g.fill.take() {
        let opaque = match &fill {
            Paint::Solid(_, a) => *a >= 1.,
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. } => stops.iter().all(|s| s.2 >= 1.),
            Paint::Image { .. } | Paint::Tiled(_) => false,
        };
        let pieces = if filled { cut::fills(&g.contours, cut_at, if opaque { OVERLAP } else { 0. }) } else { vec![g.contours.clone()] };
        if filled && fill.stops().is_some() {
            // Its colours, and where they end, may be under the area.
            match gradient(&fill, &pieces, page, areas) {
                Some(p) => fill = p,
                None => fill = Paint::Solid(0, 0.),
            }
        }
        let mut fill = Some(fill);
        picture(&mut fill, fonts);
        for contours in pieces {
            o.push(Command::Figure(Box::new(Figure { contours, fill: fill.clone(), stroke: None })));
        }
    }
    if let (Some(s), Some(h)) = (g.stroke, half) {
        let contours = if stroked { cut::strokes(&g.contours, cut_at, h) } else { std::mem::take(&mut g.contours) };
        if !contours.is_empty() {
            o.push(Command::Figure(Box::new(Figure { contours, fill: None, stroke: Some(s) })));
        }
    }
}
/// A gradient as the pixels that are seen of it.
fn gradient(fill: &Paint, pieces: &[cut::Contours], page: Area, areas: &[Area]) -> Option<Paint> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in pieces.iter().flatten().flat_map(|c| &c.0) {
        b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
    }
    let b = [b[0].max(page[0]).floor(), b[1].max(page[1]).floor(), b[2].min(page[2]).ceil(), b[3].min(page[3]).ceil()];
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    if w <= 0. || h <= 0. {
        return None;
    }
    let side = |v: f32| (v * 1.5).ceil().clamp(1., 1500.) as u32;
    let (iw, ih) = (side(w), side(h));
    let at = |x: f32, y: f32| match fill {
        Paint::Linear { a, b, .. } => {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx * dx + dy * dy;
            if l > 0. { ((x - a.0) * dx + (y - a.1) * dy) / l } else { 0. }
        }
        Paint::Radial { center, radio, .. } => (x - center.0).hypot(y - center.1) / radio.max(1e-3),
        Paint::Oval { m, .. } => {
            // One for each point: only the pixels of a small picture.
            render::figure::oval_way(m).map_or(0., |way| way(x, y))
        }
        // As it is painted: on the way to each side, and nothing towards one the rectangle is at.
        Paint::Rectangular { m, focus: [l, t, r, b], .. } => {
            let det = m[0] * m[3] - m[1] * m[2];
            let (x, y) = (x - m[4], y - m[5]);
            let (u, v) = ((x * m[3] - y * m[2]) / det, (y * m[0] - x * m[1]) / det);
            let way = |d: f32, w: f32| if w > 1e-4 { d / w } else { 0. };
            way(l - u, *l).max(way(t - v, *t)).max(way(u - r, 1. - r)).max(way(v - b, 1. - b))
        }
        Paint::Solid(..) | Paint::Image { .. } | Paint::Tiled(_) => 0.,
    };
    let stops = fill.stops()?;
    if stops.is_empty() || matches!(fill, Paint::Oval { m, .. } | Paint::Rectangular { m, .. } if m[0] * m[3] == m[1] * m[2]) {
        return None;
    }
    let im = image::RgbaImage::from_fn(iw, ih, |i, j| {
        let (x, y) = (b[0] + (i as f32 + 0.5) * w / iw as f32, b[1] + (j as f32 + 0.5) * h / ih as f32);
        if areas.iter().any(|a| x >= a[0] && x <= a[2] && y >= a[1] && y <= a[3]) {
            return image::Rgba([0, 0, 0, 255]);
        }
        let (c, alpha) = color_at(stops, at(x, y).clamp(0., 1.));
        image::Rgba([(c >> 16) as u8, (c >> 8) as u8, c as u8, (alpha.clamp(0., 1.) * 255.).round() as u8])
    });
    let data = Arc::new(render::image_write::png_of(&im.into())?);
    Some(Paint::Image { data, clip: [0.; 4], m: [w, 0., 0., h, b[0], b[1]], alpha: 1., look: Default::default() })
}

/// The letters that are left, in as many pieces as there are gaps between them.
fn text(c: &Command, clip: Area, areas: &[Area], ink: &mut Ink, o: &mut Vec<Command>) {
    let Command::Text { x, y, size, color, shape, rotation } = c else { return };
    let gone: BTreeSet<u32> = shape.glyphs.iter().filter(|g| {
        let b = box_of(shape, g, (*x, *y), *size, *rotation, ink);
        // What is out of the page, or of what lets it be seen, is not seen.
        !meets(b.page(), clip) || areas.iter().any(|a| b.is_in(*a))
    }).map(|g| g.byte).collect();
    let same_line = areas.iter().any(|a| letters::on_line(*a, (*x, *y), *size, *rotation));
    if gone.is_empty() && !same_line {
        return o.push(c.clone());
    }
    let mut starts: Vec<u32> = shape.glyphs.iter().map(|g| g.byte).collect();
    starts.sort_unstable();
    starts.dedup();
    let end = |b: u32| starts.get(starts.partition_point(|s| *s <= b)).map_or(shape.text.len(), |s| *s as usize);
    let (sn, cs) = letters::turn(*rotation);
    // Also apart what an area is over or under and does not reach, as `.` or `a`: what is laid out
    // again beside it could be taller.
    let hidden = same_line.then(|| {
        line::Hidden::new(areas.iter().filter(|a| letters::on_line(**a, (*x, *y), *size, *rotation)).map(|a| {
            let b = letters::along(*a, (*x, *y), *rotation);
            (b.0, b.1)
        }).collect())
    });
    let zone = |g: &Glyph| hidden.as_ref().and_then(|h| h.zone(g.x * size, (g.x + g.advance) * size));
    for run in shape.glyphs.chunk_by(|a, b| a.byte == b.byte || !gone.contains(&a.byte) && !gone.contains(&b.byte) && zone(a) == zone(b)).filter(|r| !gone.contains(&r[0].byte)) {
        let bytes: BTreeSet<u32> = run.iter().map(|g| g.byte).collect();
        let (mut text, mut at) = (String::new(), std::collections::HashMap::new());
        for b in bytes {
            at.insert(b, text.len() as u32);
            text.push_str(shape.text.get(b as usize..end(b)).unwrap_or(""));
        }
        let from = run[0].x;
        // To thousandths, as they are written: what they were counted from does not show.
        let place = |x: f32| if same_line { x } else { (x * 1000.).round() / 1000. };
        let glyphs: Vec<Glyph> = run.iter().map(|g| Glyph { x: place(g.x - from), byte: at[&g.byte], ..*g }).collect();
        let width = glyphs.last().map_or(0., |g| g.x + g.advance);
        // Only the fonts it uses.
        let mut faces: Vec<Arc<render::Face>> = vec![];
        let glyphs = glyphs.into_iter().map(|g| {
            let f = &shape.faces[g.face as usize];
            let k = faces.iter().position(|q| q.key == f.key).unwrap_or_else(|| {
                faces.push(f.clone());
                faces.len() - 1
            });
            Glyph { face: k as u8, ..g }
        }).collect();
        // Where it goes in the end is for `line` to say.
        let (px, py) = (x + from * size * cs, y - from * size * sn);
        o.push(Command::Text { x: px, y: py, size: *size, color: *color, rotation: *rotation, shape: Arc::new(Shape { text: text.into(), faces, glyphs, width, rtl: shape.rtl, look: shape.look }) });
    }
}

/// The page as a picture, with the areas painted black in its pixels before anything else is done
/// with them. If there cannot be one, the page is left black.
fn as_picture(p: &mut Page, areas: &[Area], painter: &mut Painter) {
    let (w, h) = (p.width, p.height);
    let k = PAGE_DETAIL.min((MAX_PAGE_PIXELS / (w * h).max(1.)).sqrt());
    let (iw, ih) = (((w * k).ceil() as usize).max(1), ((h * k).ceil() as usize).max(1));
    let mut px = vec![0xFF_FFFFu32; iw * ih];
    let photo = p.commands.iter().any(|c| matches!(c, Command::Image { .. }) || matches!(c, Command::Figure(g) if matches!(g.fill, Some(Paint::Image { .. }))));
    // A letter of a font that is not there cannot be painted.
    p.commands.retain(|c| !matches!(c, Command::Text { shape, .. } if shape.glyphs.iter().any(|g| g.face as usize >= shape.faces.len())));
    let (kx, ky) = (iw as f32 / w.max(1e-3), ih as f32 / h.max(1e-3));
    painter.paint(&mut Canvas::new(&mut px, iw, ih), &p.commands, k, 0., 0.);
    painter.clear_images();
    for a in areas {
        let (x0, x1) = ((a[0] * k.min(kx)).floor() as usize, ((a[2] * k.max(kx)).ceil() as usize + 1).min(iw));
        let (y0, y1) = ((a[1] * k.min(ky)).floor() as usize, ((a[3] * k.max(ky)).ceil() as usize + 1).min(ih));
        for row in px.chunks_exact_mut(iw).take(y1).skip(y0) {
            row[x0.min(x1)..x1].fill(0);
        }
    }
    let rgb = render::canvas::rgb8(&px);
    let kind = image::ExtendedColorType::Rgb8;
    let data = if photo { render::image_write::jpeg(&rgb, iw as u32, ih as u32, kind, 90) } else { render::image_write::png(&rgb, iw as u32, ih as u32, kind) };
    p.commands = match data {
        Some(d) => vec![Command::Image { x: 0., y: 0., w, h, data: Arc::new(d), clip: [0.; 4] }],
        None => vec![Command::Rect { x: 0., y: 0., w, h, color: 0 }],
    };
}
