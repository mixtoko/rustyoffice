//! Elbow and curved connectors read from ODF: LibreOffice routes them by itself, so the box only
//! says where the ends are. They are turned into the OOXML preset that leaves each shape
//! perpendicular to its glued side (as the editor does, `presentation::edit::ConnectorKind`).
use super::geometry;
use super::model::{Cmd, Kind, Rect, Shape};

/// Gives a glued elbow or curved connector its preset and box.
pub(super) fn orient(f: &mut Shape) {
    let (Kind::Connector(prst), Some(en)) = (&f.kind, f.link) else { return };
    let family = if prst.starts_with("bentConnector") {
        "bentConnector"
    } else if prst.starts_with("curvedConnector") {
        "curvedConnector"
    } else {
        return;
    };
    // OOXML sites: 0 top, 1 left, 2 bottom, 3 right.
    let vertical = |s: Option<(u32, u32)>| s.map(|(_, k)| k % 2 == 0);
    let v0 = vertical(en.begin).or(vertical(en.end)).unwrap_or(false);
    let v1 = vertical(en.end).or(vertical(en.begin)).unwrap_or(false);
    let (a, b) = f.bbox.ends();
    let prst = format!("{family}{}", if v0 == v1 { 3 } else { 2 });
    f.bbox = if v0 {
        // A quarter turn: the preset's first leg goes down or up.
        let c = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
        let (w, h) = ((b.1 - a.1).abs(), (b.0 - a.0).abs());
        Rect { x: (c.0 - w / 2.).round() as i64, y: (c.1 - h / 2.).round() as i64, w: w.round() as i64, h: h.round() as i64, rot: 90., fh: a.1 > c.1, fv: a.0 < c.0 }
    } else {
        Rect { x: a.0.min(b.0).round() as i64, y: a.1.min(b.1).round() as i64, w: (b.0 - a.0).abs().round() as i64, h: (b.1 - a.1).abs().round() as i64, rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    };
    f.kind = Kind::Connector(prst);
}

/// How a bent or curved connector goes, for what ODF and reading it again do not tell: its preset,
/// its turn and its adjust values, as ` ro:route="preset turn values"`. Of a straight one, how its text
/// is turned: in ODF it is level.
pub(super) fn route(f: &Shape) -> String {
    let Kind::Connector(prst) = &f.kind else { return String::new() };
    if matches!(prst.as_str(), "line" | "straightConnector1") {
        let turned = f.bbox.rot.abs() > 0.01 && f.text.as_ref().is_some_and(|t| !t.upright && t.paragraphs.iter().any(|p| !p.runs.is_empty()));
        return if turned { format!(" ro:route=\"line {}\"", f.bbox.rot.rem_euclid(360.)) } else { String::new() };
    }
    if !prst.starts_with("bent") && !prst.starts_with("curved") {
        return String::new();
    }
    // As it would be read without it.
    let (a, b) = f.bbox.ends();
    let mut g = Shape::fresh(Kind::Connector(format!("{}Connector3", if prst.starts_with("bent") { "bent" } else { "curved" })));
    g.bbox = placed(a, b, 0.);
    g.link = f.link;
    orient(&mut g);
    let near = |a: i64, b: i64| (a - b).abs() < 1000;
    let same = g.kind == f.kind && (g.bbox.rot - f.bbox.rot).abs() < 0.01 && (g.bbox.fh, g.bbox.fv) == (f.bbox.fh, f.bbox.fv) && near(g.bbox.x, f.bbox.x) && near(g.bbox.w, f.bbox.w);
    if same {
        return String::new();
    }
    let v = super::extras::get(&f.extras, "bend").or(super::extras::get(&f.extras, "bends")).unwrap_or("");
    let v: String = v.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '-')).collect();
    format!(" ro:route=\"{prst} {} {v}\"", f.bbox.rot)
}
/// The box, turned `rot` degrees, of a connector from `a` to `b`.
fn placed(a: (f64, f64), b: (f64, f64), rot: f64) -> Rect {
    let (cx, cy) = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let (s, c) = (-rot).to_radians().sin_cos();
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (dx, dy) = ((dx * c - dy * s).round(), (dx * s + dy * c).round());
    Rect { x: (cx - dx.abs() / 2.).round() as i64, y: (cy - dy.abs() / 2.).round() as i64, w: dx.abs() as i64, h: dy.abs() as i64, rot, fh: dx < 0., fv: dy < 0. }
}
/// The other way: gives a connector, which has its ends, the way it goes.
pub(super) fn follow(f: &mut Shape, route: &str) {
    let mut v = route.split(' ');
    if let Some(turn) = route.strip_prefix("line ") {
        if let (Some(rot), Kind::Connector(p)) = (turn.trim().parse::<f64>().ok().filter(|r| (0. ..360.).contains(r)), &f.kind) {
            if p == "straightConnector1" {
                let (a, b) = f.bbox.ends();
                f.bbox = placed(a, b, rot);
            }
        }
        return;
    }
    let Some(prst) = v.next().filter(|p| ["bentConnector", "curvedConnector"].iter().any(|n| p.strip_prefix(n).is_some_and(|k| matches!(k, "2" | "3" | "4" | "5")))) else { return };
    let Some(rot) = v.next().and_then(|r| r.parse::<f64>().ok()).filter(|r| (0. ..360.).contains(r)) else { return };
    let (a, b) = f.bbox.ends();
    f.bbox = placed(a, b, rot);
    f.kind = Kind::Connector(prst.into());
    let bends: Vec<String> = v.next().unwrap_or("").split(',').take(3).filter_map(|n| n.parse::<i32>().ok()).map(|n| n.to_string()).collect();
    if !bends.is_empty() && !prst.ends_with('2') {
        f.extras.push((if prst.ends_with('3') { "bend" } else { "bends" }.into(), bends.join(",")));
    }
    f.extras.push(("routed".into(), String::new()));
}
fn is_curved(f: &Shape) -> bool {
    matches!(&f.kind, Kind::Connector(p) if p.starts_with("curved"))
}
/// Leaves for later (`settle`) the way that ODF says of a connector: to read it, its shapes have to be known.
pub(super) fn said(f: &mut Shape, skew: &str, d: &str) {
    if d.len() <= 2000 && skew.len() <= 80 && (!d.is_empty() || !skew.is_empty() || is_curved(f)) {
        f.extras.push(("said".into(), format!("{skew}|{d}")));
    }
}
/// Reads what `said` left, with how much the `lines` of its shapes go out of them (`out_of`).
pub(super) fn settle(f: &mut Shape, lines: [f64; 2]) {
    let Some(k) = f.extras.iter().position(|e| e.0 == "said") else { return };
    let v = f.extras.remove(k).1;
    let (skew, d) = v.split_once('|').unwrap_or_default();
    // It may have the one that this program wrote.
    let routed = |f: &Shape| super::extras::get(&f.extras, "routed").is_some();
    if is_curved(f) && d.is_empty() {
        f.extras.push((super::extras::ROUNDED.into(), "1".into()));
    }
    if !routed(f) {
        drawn(f, d, skew, lines);
    }
    keep_skew(f, skew, d);
    if let Some(k) = skew.split_whitespace().next().and_then(super::read_odp::length).filter(|_| !routed(f)) {
        f.extras.push(("skew".into(), k.to_string()));
    }
}
/// The way LibreOffice drew a connector (`svg:d`, in hundredths of a millimetre), as a route: its own rules
/// go round the shapes, and what it says to have moved (`draw:line-skew`) is from where they put it.
pub(super) fn drawn(f: &mut Shape, d: &str, said: &str, lines: [f64; 2]) {
    let Kind::Connector(prst) = &f.kind else { return };
    let family = prst.trim_end_matches('3').to_string();
    if family.len() == prst.len() || d.len() > 2000 {
        return;
    }
    let v = geometry::svg_path(d, 1., 1.).cmds;
    let (a, b) = f.bbox.ends();
    let point = |x: f64, y: f64| (x * 360., y * 360.);
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 18_000. && (p.1 - q.1).abs() < 18_000.;
    let Some(Cmd::M(x, y)) = v.first() else { return };
    if !near(point(*x, *y), a) {
        return;
    }
    // Its corners, from one end to the other.
    let mut t = vec![point(*x, *y)];
    if family.starts_with("curved") {
        let c: Vec<[(f64, f64); 3]> = v[1..].iter().map_while(|c| if let Cmd::C([a, b, c, d, e, f]) = c { Some([point(*a, *b), point(*c, *d), point(*e, *f)]) } else { None }).collect();
        if c.len() + 1 != v.len() || c.is_empty() || c.len() > 4 {
            return;
        }
        // As PowerPoint draws them, each curve goes from the middle of a leg to that of the next one, along both.
        let across = (c[0][0].0 - t[0].0).abs() >= (c[0][0].1 - t[0].1).abs();
        let turns = |c: &[(f64, f64); 3], flat: bool| if flat { (c[1].0 - c[2].0).abs() < NEAR && (c[1].1 - c[2].1).abs() > NEAR } else { (c[1].1 - c[2].1).abs() < NEAR && (c[1].0 - c[2].0).abs() > NEAR };
        if c.len() > 1 && c.iter().enumerate().all(|(k, c)| turns(c, across == (k % 2 == 0))) {
            f.extras.push((super::extras::ROUNDED.into(), "1".into()));
            for (k, c) in c.iter().enumerate() {
                let last = t[k];
                t.push(if across == (k % 2 == 0) { (c[2].0, last.1) } else { (last.0, c[2].1) });
            }
            t.push(c[c.len() - 1][2]);
        } else if c.len() > 2 {
            return;
        } else {
            t.extend(own_legs(t[0], &c));
        }
    } else {
        for c in &v[1..] {
            let Cmd::L(x, y) = c else { return };
            t.push(point(*x, *y));
        }
    }
    if t.len() < 3 || !near(t[t.len() - 1], b) {
        return;
    }
    // Along each axis by turns.
    let flat = (t[1].0 - t[0].0).abs() >= (t[1].1 - t[0].1).abs();
    let off = |(i, w): (usize, &[(f64, f64)])| if flat == (i % 2 == 0) { (w[1].1 - w[0].1).abs() } else { (w[1].0 - w[0].0).abs() };
    let legs = t.len() - 1;
    if legs > 5 || t.windows(2).enumerate().any(|w| off(w) > 1000.) {
        return;
    }
    skewed(&mut t, flat, said, lines);
    through(f, &family, &t, flat);
}
/// The corners after `p` of the one or two curves that LibreOffice draws in its own way, each from the middle of a
/// leg to that of another and with its handles half as long again.
fn own_legs(p: (f64, f64), c: &[[(f64, f64); 3]]) -> Vec<(f64, f64)> {
    let q = c[c.len() - 1][2];
    let part = |p: (f64, f64), c: (f64, f64)| (p.0 + (c.0 - p.0) / 1.5, p.1 + (c.1 - p.1) / 1.5);
    let (one, last) = (part(p, c[0][0]), part(q, c[c.len() - 1][1]));
    let flat = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() >= (p.1 - q.1).abs();
    let (h0, h1, mid) = (flat(p, one), flat(q, last), c[0][2]);
    let mut t = match (c.len(), h0 == h1) {
        (1, true) => vec![one, if h0 { (one.0, q.1) } else { (q.0, one.1) }],
        (1, false) => vec![if h0 { (q.0, p.1) } else { (p.0, q.1) }],
        (_, true) if h0 => vec![one, (one.0, mid.1), (last.0, mid.1), last],
        (_, true) => vec![one, (mid.0, one.1), (mid.0, last.1), last],
        _ if h0 => vec![one, (one.0, last.1), last],
        _ => vec![one, (last.0, one.1), last],
    };
    t.push(q);
    t
}
/// Gives a connector the preset that goes through these corners, both ends included, which are along each axis by turns.
fn through(f: &mut Shape, family: &str, t: &[(f64, f64)], flat: bool) {
    let (a, b, legs) = (t[0], t[t.len() - 1], t.len() - 1);
    let rot = if flat { 0. } else { 90. };
    let mut r = placed(a, b, rot);
    // Along the first leg, and across it, as the box sees them.
    let u = |p: (f64, f64)| if flat { (p.0 - a.0, p.1 - a.1) } else { (p.1 - a.1, a.0 - p.0) };
    let (w, h) = u(b);
    let least = |v: f64| if v.abs() < 1270. { 1270. } else { v };
    let share = |v: f64, all: f64| ((v / least(all) * 100_000.).clamp(-2e9, 2e9).round() as i64).to_string();
    let bends = match legs {
        3 => vec![share(u(t[1]).0, w)],
        4 => vec![share(u(t[1]).0, w), share(u(t[2]).1, h)],
        5 => vec![share(u(t[1]).0, w), share(u(t[2]).1, h), share(u(t[3]).0, w)],
        _ => vec![],
    };
    if legs > 2 {
        r.w = r.w.max(1270);
    }
    if legs > 3 {
        r.h = r.h.max(1270);
    }
    f.bbox = r;
    f.kind = Kind::Connector(format!("{family}{legs}"));
    if legs > 3 || bends.first().is_some_and(|b| !matches!(b.parse(), Ok(49_990..=50_010))) {
        f.extras.push((if legs == 3 { "bend" } else { "bends" }.into(), bends.join(",")));
    }
    f.extras.push(("routed".into(), String::new()));
}
/// Takes out of a connector whether it has distances of its own and goes by itself: asked only once.
pub(super) fn spaced(f: &mut Shape) -> bool {
    let k = f.extras.iter().position(|e| e.0 == "spaced");
    k.map(|k| f.extras.remove(k)).is_some()
}
/// The way of a connector that keeps its own distances (`extras::SPACING`) from its two shapes, which LibreOffice looks
/// for when it opens it: its `svg:d` is always for half a centimetre. The shortest one of those with fewer legs
/// that does not come nearer to them.
pub(super) fn keep_away(f: &mut Shape, one: &Rect, two: &Rect) {
    type P = (f64, f64);
    let (Kind::Connector(prst), Some(super::model::Link { begin: Some((_, i)), end: Some((_, j)) })) = (&f.kind, f.link) else { return };
    let family = prst.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    let far: Vec<f64> = super::extras::get(&f.extras, super::extras::SPACING).unwrap_or("").split(' ').filter_map(|v| v.parse().ok()).collect();
    let upright = |r: &Rect| r.rot.rem_euclid(180.) == 0.;
    if !matches!(&*family, "bentConnector" | "curvedConnector") || far.len() != 4 || i.max(j) > 3 || !upright(one) || !upright(two) {
        return;
    }
    // Their lines count: this is what the thinnest one takes.
    const LINE: f64 = 53. * 360.;
    let grown = |r: &Rect, x: f64, y: f64| [r.x as f64 - x, r.y as f64 - y, r.x as f64 + r.w as f64 + x, r.y as f64 + r.h as f64 + y];
    let shapes = [grown(one, 0., 0.), grown(two, 0., 0.)];
    let room = [grown(one, far[0] + LINE, far[1] + LINE), grown(two, far[2] + LINE, far[3] + LINE)];
    let (p, q) = f.bbox.ends();
    // Where a leg can be: at each side of the room of both, halfway between them if there is a gap (and only there if it is wide enough), and at the ends.
    let places = |k: usize| {
        let (a, b, c, d) = (shapes[0], shapes[1], room[0], room[1]);
        let end = |e: P| if k == 0 { e.0 } else { e.1 };
        let mut v = vec![c[k], c[k + 2], d[k], d[k + 2]];
        for (one, two, x, y) in [(a, b, c, d), (b, a, d, c)] {
            if one[k + 2] < two[k] {
                if x[k + 2] <= y[k] {
                    v.retain(|p| *p != x[k + 2] && *p != y[k]);
                }
                v.push((one[k + 2] + two[k]) / 2.);
            }
        }
        v.extend([end(p), end(q)]);
        v
    };
    let places = [places(0), places(1)];
    let through_it = |p: P, q: P, b: &[f64; 4]| p.0.min(q.0) < b[2] && p.0.max(q.0) > b[0] && p.1.min(q.1) < b[3] && p.1.max(q.1) > b[1];
    let out = |s: u32| [(0., -1.), (-1., 0.), (0., 1.), (1., 0.)][s as usize];
    let (u, v) = (out(i), out(j));
    let flat = u.0 != 0.;
    // Of two as good, up and to the left; from two equal sides, the other way.
    let side = if i == j { -1. } else { 1. };
    let mut best: Option<((usize, usize, i64, f64), Vec<P>)> = None;
    for legs in if flat == (v.0 != 0.) { vec![3, 5] } else { vec![2, 4] } {
        // All the places for the legs between the first and the last one, by turns.
        let sets: Vec<&Vec<f64>> = (0..legs - 2).map(|k| &places[(flat != (k % 2 == 0)) as usize]).collect();
        for n in 0..sets.iter().map(|s| s.len()).product() {
            let (mut t, mut n) = (vec![p], n);
            for (k, s) in sets.iter().enumerate() {
                let (at, last) = (s[n % s.len()], t[k]);
                n /= s.len();
                t.push(if flat == (k % 2 == 0) { (at, last.1) } else { (last.0, at) });
            }
            let last = t[t.len() - 1];
            t.extend([if v.0 != 0. { (last.0, q.1) } else { (q.0, last.1) }, q]);
            let leaves = |a: P, b: P, u: P| (b.0 - a.0) * u.0 + (b.1 - a.1) * u.1 > 0.;
            if !leaves(p, t[1], u) || !leaves(q, t[legs - 1], v) {
                continue;
            }
            let legs_of = || t.windows(2).enumerate();
            let crossed = legs_of().map(|(_, w)| shapes.iter().filter(|b| through_it(w[0], w[1], b)).count()).sum();
            let near = legs_of().map(|(k, w)| (k > 0 && through_it(w[0], w[1], &room[0])) as usize + (k + 1 < legs && through_it(w[0], w[1], &room[1])) as usize).sum();
            let long: f64 = legs_of().map(|(_, w)| (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs() + 540_000.).sum();
            let cost = (crossed, near, (long / 360.).round() as i64, side * t.iter().map(|p| p.0 + p.1).sum::<f64>());
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, t));
            }
        }
    }
    let Some((_, t)) = best else { return };
    f.extras.retain(|e| !matches!(&*e.0, "bend" | "bends" | "routed" | "skew"));
    through(f, &family, &t, flat);
    // What was read is still of this connector.
    let now = way_it_goes(f);
    if let Some(k) = f.extras.iter_mut().find(|e| e.0 == super::extras::SKEWS) {
        let said = k.1.rsplit_once('|').map_or("|", |v| v.0);
        k.1 = format!("{said}|{now}");
    }
}
/// The legs moved by hand, where LibreOffice shows them: what it writes in `svg:d` does not always have them moved.
/// It has none if the first one is still where it goes by itself: half a centimetre out of its shape and of the
/// line of it, or halfway between both ends.
fn skewed(t: &mut [(f64, f64)], flat: bool, said: &str, lines: [f64; 2]) {
    let by: Vec<f64> = said.split_whitespace().take(3).map(|v| super::read_odp::length(v).unwrap_or(0) as f64).collect();
    let last = t.len() - 1;
    if last < 3 || by.iter().all(|v| v.abs() < NEAR) {
        return;
    }
    let along = |p: (f64, f64)| if flat { p.0 } else { p.1 };
    let (a, b, first) = (along(t[0]), along(t[last]), along(t[1]));
    let round = last > 3 || (first - a) * (first - b) > 0.;
    let edge = match first > a {
        _ if !round => (a + b) / 2.,
        true if last > 3 => a + lines[0] + OUT,
        true => (a + lines[0]).max(b + lines[1]) + OUT,
        false if last > 3 => a - lines[0] - OUT,
        false => (a - lines[0]).min(b - lines[1]) - OUT,
    };
    if (first - edge).abs() > NEAR {
        return;
    }
    // The legs that can be moved are those between the first and the last one, each across itself.
    for (k, v) in by.into_iter().take(last - 2).enumerate() {
        for p in &mut t[k + 1..=k + 2] {
            if flat == (k % 2 == 0) {
                p.0 += v;
            } else {
                p.1 += v;
            }
        }
    }
}
/// How far from its shapes LibreOffice takes a connector round them.
const OUT: f64 = 180_000.;
/// What rounding to hundredths of a millimetre leaves is not a difference.
const NEAR: f64 = 1100.;
/// How a connector goes, to know if it is still as it was read.
fn way_it_goes(f: &Shape) -> String {
    let Kind::Connector(prst) = &f.kind else { return String::new() };
    let v = super::extras::get(&f.extras, "bend").or(super::extras::get(&f.extras, "bends")).unwrap_or("50000");
    format!("{prst} {} {} {} {} {} {v}", f.bbox.rot, f.bbox.fh as u8, f.bbox.fv as u8, f.bbox.w, f.bbox.h)
}
/// Keeps what LibreOffice said to have moved from a connector that has its route already, and its path:
/// without one, it draws the curves as PowerPoint does, so theirs is always kept.
pub(super) fn keep_skew(f: &mut Shape, said: &str, d: &str) {
    let has = |k| super::extras::get(&f.extras, k).is_some();
    if has("routed") || has(super::extras::STUBS) || is_curved(f) && !d.is_empty() {
        let clean = |v: &str, most: usize| if v.len() > most { String::new() } else { v.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ' ' | ',')).collect() };
        f.extras.push((super::extras::SKEWS.into(), format!("{}|{}|{}", clean(said, 80), clean(d, 500), way_it_goes(f))));
    }
}
/// The `draw:line-skew` of a connector, and its `svg:d` if it is still where it was.
pub(super) fn written_skew(f: &Shape, lines: [f64; 2]) -> String {
    // One that LibreOffice looks for by itself, and draws in its own way: it has to have some path for that.
    let (x, y) = f.bbox.ends().0;
    let begins = || format!("M{:.0} {:.0}", x / 360., y / 360.);
    let some = is_curved(f) && super::extras::get(&f.extras, super::extras::ROUNDED).is_none() && super::extras::get(&f.extras, super::extras::SKEWS).is_some_and(|v| v.contains("|M"));
    let kept = super::extras::get(&f.extras, super::extras::SKEWS).and_then(|v| v.split_once('|')).and_then(|(said, v)| Some((said, v.split_once('|')?)));
    let (said, d) = match kept.filter(|k| k.1.1 == way_it_goes(f)) {
        // From where it begins, which is where it is now.
        Some((said, (d, _))) => {
            let rest = d.strip_prefix('M').and_then(|v| v.find(|c: char| c.is_ascii_alphabetic()).map(|i| &v[i..])).unwrap_or("");
            (said.to_string(), if rest.is_empty() && !some { String::new() } else { begins() + rest })
        }
        None => (skew(f, lines).map_or(String::new(), |k| super::write_odp::cm(k)), if some { begins() } else { String::new() }),
    };
    [("draw:line-skew", said), ("svg:d", d)].iter().filter(|v| !v.1.is_empty()).map(|(k, v)| format!(" {k}=\"{}\"", super::dom::xml_escape(v))).collect()
}
/// Whether a connector already goes as it should; asked only once.
pub(super) fn routed(f: &mut Shape) -> bool {
    let k = f.extras.iter().position(|e| e.0 == "routed");
    k.map(|k| f.extras.remove(k)).is_some()
}

/// How much the line of a shape goes out of it, which LibreOffice counts for its connectors: half of its width,
/// and the thinnest one a hundredth of a millimetre.
pub(super) fn out_of(f: &Shape) -> f64 {
    f.line.as_ref().filter(|l| l.color.is_some()).map_or(0., |l| (l.width.max(0) as f64 / 2.).max(360.))
}
/// A connector glued to the same side of its two shapes, whose `lines` go out so much, goes round them: where
/// LibreOffice puts its middle leg, half a centimetre out, and where its ends are, on the axis of that side.
fn round(f: &Shape, lines: [f64; 2]) -> Option<(f64, f64, f64)> {
    let l = f.link?;
    let side = l.begin?.1 % 4;
    if l.end?.1 % 4 != side || !matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) {
        return None;
    }
    let (a, b) = f.bbox.ends();
    let (p, q) = if side % 2 == 0 { (a.1, b.1) } else { (a.0, b.0) };
    // A box has some width, though both ends are in a row.
    let (at, q) = if (q - p).abs() <= 1271. { (p, p + 1270.) } else { (q, q) };
    Some((if side < 2 { (p - lines[0]).min(at - lines[1]) - OUT } else { (p + lines[0]).max(at + lines[1]) + OUT }, p, q))
}
/// Which way the first leg of a connector goes on the page, across or down: along the axis or against it.
fn way(b: &Rect) -> f64 {
    let q = (b.rot / 90.).round().rem_euclid(4.) as u8;
    if (q >= 2) != b.fh { -1. } else { 1. }
}
/// The middle leg moved away from the centre (`draw:line-skew`, in EMU) of a connector, from its
/// adjust value; `None` in the centre or without that leg. `lines`: those of its shapes (`out_of`).
pub(super) fn skew(f: &Shape, lines: [f64; 2]) -> Option<i64> {
    if let Some((edge, p, q)) = round(f, lines) {
        let v: f64 = super::extras::get(&f.extras, "bend")?.parse().ok()?;
        let x = p + (q - p) * v / 100_000. - edge;
        return (x.abs() >= NEAR).then_some(x.round() as i64);
    }
    let v: f64 = super::extras::get(&f.extras, "bend")?.parse().ok()?;
    let x = (v / 100_000. - 0.5) * f.bbox.w as f64 * way(&f.bbox);
    (matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) && x.abs() >= 1.).then_some(x.round() as i64)
}
/// Turns the `skew` read from ODF, once the connector has its box, into its adjust value (`bend`).
pub(super) fn bend(f: &mut Shape, lines: [f64; 2]) {
    let skew = f.extras.iter().position(|e| e.0 == "skew").map(|i| f.extras.remove(i).1.parse::<f64>().unwrap_or(0.));
    if f.link.is_some() && f.bbox.w < 1270 && round(f, lines).is_some() {
        // The leg is a part of the width of the box, which cannot be none.
        f.bbox.w = 1270;
    }
    if let Some((edge, p, q)) = round(f, lines) {
        let adj = (edge + skew.unwrap_or(0.) - p) / (q - p) * 100_000.;
        f.extras.push(("bend".into(), (adj.clamp(-2e9, 2e9).round() as i64).to_string()));
        return;
    }
    let Some(v) = skew else { return };
    if v != 0. && f.bbox.w > 0 && matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) {
        let adj = (0.5 + v * way(&f.bbox) / f.bbox.w as f64) * 100_000.;
        f.extras.push(("bend".into(), (adj.clamp(-1e6, 1e6).round() as i64).to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::Link;
    use super::*;

    #[test]
    fn glued_elbows_turn_and_keep_their_ends() {
        let mut f = Shape::fresh(Kind::Connector("bentConnector3".into()));
        f.bbox = Rect { x: 1000, y: 2000, w: 5000, h: 8000, ..Default::default() };
        f.link = Some(Link { begin: Some((1, 2)), end: Some((2, 0)) });
        let before = f.bbox.ends();
        orient(&mut f);
        let after = f.bbox.ends();
        let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 2. && (p.1 - q.1).abs() < 2.;
        assert!(near(before.0, after.0) && near(before.1, after.1), "{before:?} {after:?}");
        assert_eq!((f.bbox.rot, &f.kind), (90., &Kind::Connector("bentConnector3".into())));
        // Mixed directions: one bend.
        f.link = Some(Link { begin: Some((1, 3)), end: Some((2, 0)) });
        orient(&mut f);
        assert_eq!(f.kind, Kind::Connector("bentConnector2".into()));
        // The middle leg set apart goes and comes back, whichever way the connector looks.
        for (rot, fh) in [(0., false), (0., true), (90., false), (90., true), (180., false), (270., true)] {
            let mut c = Shape::fresh(Kind::Connector("bentConnector3".into()));
            c.bbox = Rect { w: 4_000_000, h: 1_000_000, rot, fh, ..Default::default() };
            c.extras.push(("bend".into(), "20000".into()));
            let s = skew(&c, [0.; 2]).unwrap();
            assert_eq!(s.abs(), 1_200_000);
            c.extras = vec![("skew".into(), s.to_string())];
            bend(&mut c, [0.; 2]);
            assert_eq!(c.extras, [("bend".to_string(), "20000".to_string())]);
        }
        // Straight connectors are left alone.
        let mut g = Shape::fresh(Kind::Connector("straightConnector1".into()));
        g.link = f.link;
        g.bbox = Rect { w: 10, h: 10, ..Default::default() };
        orient(&mut g);
        assert_eq!(g.bbox.rot, 0.);
    }

    /// Ways that LibreOffice found, in hundredths of a millimetre, with their sides counted as it does.
    #[test]
    fn a_connector_keeps_the_distance_it_asks() {
        type Way = (i64, [i64; 4], [i64; 4], [u32; 2], &'static [(i64, i64)]);
        let ways: [Way; 9] = [
            (1500, [5000, 5000, 1400, 2500], [5900, 11000, 1000, 1000], [1, 0], &[(6400, 6250), (7953, 6250), (7953, 9250), (6400, 9250), (6400, 11000)]),
            (200, [5000, 5000, 1400, 800], [5800, -1000, 2600, 1000], [2, 3], &[(5700, 5800), (5700, 6053), (4747, 6053), (4747, -500), (5800, -500)]),
            (1000, [5000, 5000, 1400, 2500], [5900, 5000, 1400, 700], [2, 2], &[(5700, 7500), (5700, 8553), (6600, 8553), (6600, 5700)]),
            (1000, [5000, 5000, 1000, 800], [-1000, 1500, 1400, 700], [3, 1], &[(5000, 5400), (2700, 5400), (2700, 1850), (400, 1850)]),
            (200, [5000, 5000, 1000, 800], [6800, 5000, 1000, 1000], [3, 3], &[(5000, 5400), (4747, 5400), (4747, 6053), (6400, 6053), (6400, 5500), (6800, 5500)]),
            // No room between them: round both, and of two ways as good, up and to the left.
            (1000, [2600, 1100, 1400, 1000], [5800, 3100, 1400, 1000], [1, 3], &[(4000, 1600), (5053, 1600), (5053, 47), (1547, 47), (1547, 3600), (5800, 3600)]),
            (1000, [2600, 1100, 1400, 1000], [5800, 3100, 1400, 1000], [0, 2], &[(3300, 1100), (3300, 47), (1547, 47), (1547, 5153), (6500, 5153), (6500, 4100)]),
            (200, [2600, 1100, 1400, 1000], [5800, 3100, 1400, 1000], [3, 1], &[(2600, 1600), (2347, 1600), (2347, 2600), (7453, 2600), (7453, 3600), (7200, 3600)]),
            (500, [5000, 5000, 1000, 1000], [8200, 7000, 2600, 700], [1, 0], &[(6000, 5500), (9500, 5500), (9500, 7000)]),
        ];
        for (far, a, b, sides, way) in ways {
            let rect = |v: [i64; 4]| Rect { x: v[0] * 360, y: v[1] * 360, w: v[2] * 360, h: v[3] * 360, ..Default::default() };
            let t: Vec<(f64, f64)> = way.iter().map(|p| (p.0 as f64 * 360., p.1 as f64 * 360.)).collect();
            for family in ["bentConnector", "curvedConnector"] {
                let mut f = Shape::fresh(Kind::Connector(format!("{family}3")));
                f.bbox = placed(t[0], t[t.len() - 1], 0.);
                let [i, j] = sides.map(|s| [0, 3, 2, 1][s as usize]);
                f.link = Some(Link { begin: Some((1, i)), end: Some((2, j)) });
                let mut wanted = f.clone();
                through(&mut wanted, family, &t, i % 2 == 1);
                f.extras.push((super::super::extras::SPACING.into(), [(far * 360).to_string(), (far * 360).to_string(), (far * 360).to_string(), (far * 360).to_string()].join(" ")));
                f.extras.push(("bend".into(), "7".into()));
                keep_away(&mut f, &rect(a), &rect(b));
                assert_eq!((&f.kind, f.bbox.rot, f.bbox.w, f.bbox.h), (&wanted.kind, wanted.bbox.rot, wanted.bbox.w, wanted.bbox.h), "{way:?}");
                let bends = |f: &Shape| f.extras.iter().filter(|e| e.0.starts_with("bend")).flat_map(|e| e.1.split(',')).map(|v| v.parse::<f64>().unwrap() / 100.).map(f64::round).collect::<Vec<_>>();
                assert_eq!(bends(&f), bends(&wanted), "{way:?}");
            }
        }
    }
}
