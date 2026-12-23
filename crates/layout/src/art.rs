//! Drawing shapes with everything: outline, turn, flips, gradient, dashes and arrowheads.
use document::art::{Art, Dash, Fill, Head, HeadShape, Line};
use render::{geometry, Command, Figure, Paint, Stroke};

type Point = (f32, f32);

/// The shape in a box of `w` × `h`: what goes under its contents and what goes over them.
pub(crate) fn draw(a: &Art, w: f32, h: f32) -> (Vec<Command>, Vec<Command>) {
    let paths = if &*a.geometry.name == "custGeom" {
        geometry::custom(&a.geometry, w, h)
    } else {
        let adjust = |k: &str| {
            let v = a.geometry.child("avLst")?.children.iter().find(|g| g.attr("name") == Some(k))?;
            v.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
        };
        let name = a.geometry.attr("prst").unwrap_or("rect");
        geometry::preset(name, &adjust, w, h).or_else(|| geometry::preset("rect", &|_| None, w, h)).unwrap_or_default()
    };
    let (sin, cos) = a.rotation.to_radians().sin_cos();
    let place = |p: Point| {
        let x = if a.flip.0 { w / 2. - p.0 } else { p.0 - w / 2. };
        let y = if a.flip.1 { h / 2. - p.1 } else { p.1 - h / 2. };
        (x * cos - y * sin + w / 2., x * sin + y * cos + h / 2.)
    };
    let (mut under, mut over) = (vec![], vec![]);
    for t in paths {
        if let Some(f) = a.fill.as_ref().filter(|_| t.fill) {
            for p in paints(f, w, h) {
                let mut q = Figure { contours: t.contours.clone(), fill: Some(t.shaded(p)), stroke: None };
                q.transform(&place);
                under.push(Command::Figure(q.into()));
            }
        }
        if let Some(l) = a.line.as_ref().filter(|_| t.line) {
            let dash = match l.dash {
                Dash::Solid => render::Dash::Solid,
                Dash::Points => render::Dash::Points,
                Dash::Dashed => render::Dash::Dashed,
            };
            let mut q = Figure { contours: t.contours, fill: None, stroke: Some(Stroke { thickness: l.thickness, color: l.color, alpha: l.alpha, dash, cap: Default::default(), join: Default::default() }) };
            q.transform(&place);
            for (i, c) in [(0, q.contours.first()), (1, q.contours.last())] {
                if let (Some(e), Some((v, false))) = (l.heads[i], c) {
                    let points: Vec<Point> = if i == 0 { v.clone() } else { v.iter().rev().copied().collect() };
                    over.extend(head(&points, e, l));
                }
            }
            over.push(Command::Figure(q.into()));
        }
    }
    (under, over)
}

/// The letters of a WordArt, bent along its warp, in a box of `w` × `h`; `None` if its warp is
/// not one that is known.
pub(crate) fn fontwork(a: &Art, w: f32, h: f32, f: &mut render::Fonts) -> Option<Vec<Command>> {
    let warp = a.warp.as_ref().filter(|x| render::fontwork::is_warp(&x.preset))?;
    let lines: Vec<Vec<render::fontwork::Run>> = warp
        .lines
        .iter()
        .map(|l| {
            l.iter()
                .map(|p| {
                    let face = f.find(&p.font, p.bold, p.italic);
                    render::fontwork::Run { shape: f.shape_text(&face, &p.text), size: p.size, style: 0 }
                })
                .collect()
        })
        .collect();
    let options = render::fontwork::Options { align: warp.align, ..Default::default() };
    let bent = render::fontwork::warp(f, &warp.preset, &warp.adj, w, h, &lines, options)?;
    let (sin, cos) = a.rotation.to_radians().sin_cos();
    let place = |p: Point| {
        let x = if a.flip.0 { w / 2. - p.0 } else { p.0 - w / 2. };
        let y = if a.flip.1 { h / 2. - p.1 } else { p.1 - h / 2. };
        (x * cos - y * sin + w / 2., x * sin + y * cos + h / 2.)
    };
    let stroke = a.line.as_ref().map(|l| Stroke { thickness: l.thickness, color: l.color, alpha: l.alpha, dash: render::Dash::Solid, cap: Default::default(), join: Default::default() });
    let fill = a.fill.as_ref().map(|x| paint(x, w, h));
    let mut o = vec![];
    if let Some(s) = &warp.shadow {
        for (_, c) in &bent.letters {
            let mut q = Figure { contours: c.clone(), fill: Some(Paint::Solid(s.color, s.alpha)), stroke: None };
            q.transform(&|p| place((p.0 + s.dx, p.1 + s.dy)));
            o.push(Command::Figure(q.into()));
        }
    }
    for (_, c) in &bent.letters {
        let mut q = Figure { contours: c.clone(), fill: fill.clone(), stroke };
        q.transform(&place);
        o.push(Command::Figure(q.into()));
    }
    Some(o)
}

fn paint(f: &Fill, w: f32, h: f32) -> Paint {
    match f {
        Fill::Solid(c, a) => Paint::Solid(*c, *a),
        Fill::Gradient { stops, radial: true, .. } => Paint::Radial { center: (w / 2., h / 2.), radio: w.hypot(h) / 2., stops: stops.clone() },
        Fill::Gradient { stops, angle, .. } => {
            let (s, c) = angle.to_radians().sin_cos();
            let half = (w * c.abs() + h * s.abs()) / 2.;
            Paint::Linear { a: (w / 2. - c * half, h / 2. - s * half), b: (w / 2. + c * half, h / 2. + s * half), stops: stops.clone() }
        }
        Fill::Picture(d, how) => {
            let num = |k: &[&str], a: &str| how.as_ref().and_then(|f| f.path(k)?.num::<f32>(a)).filter(|v| v.is_finite()).map(|v| v / 100_000.);
            // The room left at each side: a picture that is there only once.
            let [l, t, r, b] = ["l", "t", "r", "b"].map(|k| num(&["stretch", "fillRect"], k).unwrap_or(0.).clamp(-100., 0.99));
            let m = [w * (1. - l - r).max(0.001), 0., 0., h * (1. - t - b).max(0.001), w * l, h * t];
            let alpha = num(&["blip", "alphaModFix"], "amt").unwrap_or(1.).clamp(0., 1.);
            Paint::Image { data: d.clone(), clip: [0.; 4], m, alpha, look: Default::default() }
        }
    }
}
/// As many as copies of a picture that is repeated.
fn paints(f: &Fill, w: f32, h: f32) -> Vec<Paint> {
    let one = paint(f, w, h);
    match f {
        Fill::Picture(_, Some(how)) => how.child("tile").and_then(|t| render::tiles::tiles(t, &one, [0., 0., w, h])),
        _ => None,
    }
    .unwrap_or_else(|| vec![one])
}

/// An arrowhead on the first point of a line.
fn head(p: &[Point], e: Head, l: &Line) -> Option<Command> {
    let a = *p.first()?;
    let b = p.iter().find(|q| (q.0 - a.0).hypot(q.1 - a.1) > 0.5)?;
    let d = (b.0 - a.0).hypot(b.1 - a.1);
    let (ux, uy) = ((b.0 - a.0) / d, (b.1 - a.1) / d);
    let unit = l.thickness.max(1.2);
    let (len, width) = (e.length * unit, e.width * unit / 2.);
    let at = |d: f32, n: f32| (a.0 + ux * d - uy * n, a.1 + uy * d + ux * n);
    // It sticks out a little to cover the square end of the line.
    let s = -l.thickness * 0.6;
    let points = match e.shape {
        HeadShape::Oval => (0..16).map(|i| (i as f32 / 16. * std::f32::consts::TAU).sin_cos()).map(|(s, c)| at(c * len / 2., s * width)).collect(),
        HeadShape::Diamond => vec![at(-len / 2., 0.), at(0., width), at(len / 2., 0.), at(0., -width)],
        HeadShape::Stealth => vec![at(s, 0.), at(len, width), at(len * 0.6, 0.), at(len, -width)],
        HeadShape::Triangle => vec![at(s, 0.), at(len, width), at(len, -width)],
    };
    Some(Command::Figure(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(l.color, l.alpha)), stroke: None }.into()))
}
