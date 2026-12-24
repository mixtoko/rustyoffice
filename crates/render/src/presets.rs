//! The preset shapes that need many formulas, read from a table of the definitions of the standard.
//!
//! A line of `presets.txt` is `name|adjust values|formulas|text area|path|path...`. The operands of
//! a formula are numbers, `w`, `h`, `$n` (an adjust value) and `gn` (a previous formula), and
//! a path is `flags;its own size;orders`. The flags are `F`, not filled, `S`, not outlined, and
//! `H`, `I`, `J` or `K`, how dark or light its fill is.
use crate::geometry::{formula, turn, GeomPath, Pen, Point, DARKER, LESS_DARK, LESS_LIGHT, LIGHTER};
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/presets.txt.z"));
/// Where the text of the other shapes goes, in lines like those of `presets.txt` without the paths.
const AREAS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/areas.txt.z"));

struct Preset {
    area: &'static str,
    paths: &'static str,
    adjust: Vec<f64>,
    guides: Vec<f64>,
    size: (f64, f64),
}
/// The lines of a table by their names. It is made once and kept.
fn lines(table: &[u8]) -> HashMap<&'static str, &'static str> {
    let table: &'static str = String::from_utf8(crate::fonts::inflate(table)).unwrap_or_default().leak();
    table.lines().filter_map(|l| l.split_once('|')).collect()
}
impl Preset {
    fn new(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Preset> {
        // Every shape that is drawn asks, and most are not here.
        static LINES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
        Self::of_line(LINES.get_or_init(|| lines(TABLE)).get(name)?, aj, w, h)
    }
    /// Only where its text goes, for one that is drawn without the table.
    fn area(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Preset> {
        static LINES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
        Self::of_line(LINES.get_or_init(|| lines(AREAS)).get(name)?, aj, w, h)
    }
    fn of_line(line: &'static str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Preset> {
        let mut t = line.splitn(4, '|');
        let (adjust, formulas, area, paths) = (t.next()?, t.next()?, t.next()?, t.next().unwrap_or(""));
        let adjust = adjust.split(',').filter_map(|a| a.split_once(' ')).map(|(k, v)| {
            let own = aj(k).filter(|x| x.is_finite()).map(f64::from);
            own.or_else(|| v.parse().ok()).unwrap_or(0.)
        });
        let mut p = Preset { area, paths, adjust: adjust.collect(), guides: vec![], size: (w as f64, h as f64) };
        for f in formulas.split(',').filter(|f| !f.is_empty()) {
            let mut t = f.split(' ');
            let op = t.next().unwrap_or("");
            let mut n = || t.next().map_or(0., |x| p.value(x));
            let v = formula(op, n(), n(), n());
            p.guides.push(v);
        }
        Some(p)
    }
    fn value(&self, t: &str) -> f64 {
        let at = |v: &[f64], k: &str| k.parse::<usize>().ok().and_then(|k| v.get(k).copied()).unwrap_or(0.);
        match t.as_bytes().first() {
            Some(b'w') => self.size.0,
            Some(b'h') => self.size.1,
            Some(b'g') => at(&self.guides, &t[1..]),
            Some(b'$') => at(&self.adjust, &t[1..]),
            _ => t.parse().unwrap_or(0.),
        }
    }
    fn path(&self, t: &str, exact: bool) -> Option<GeomPath> {
        let mut t = t.splitn(3, ';');
        let (flags, size, orders) = (t.next()?, t.next()?, t.next()?);
        let (ex, ey) = match size.split_once(' ') {
            Some((a, b)) => (self.size.0 / self.value(a), self.size.1 / self.value(b)),
            None => (1., 1.),
        };
        let mut p = Pen::new(exact);
        let mut order = "";
        let mut n = [0.; 6];
        let mut k = 0;
        for t in orders.split(' ') {
            if t.as_bytes().first().is_some_and(|c| c.is_ascii_uppercase()) {
                (order, k) = (t, 0);
                if t == "Z" {
                    p.close();
                }
                continue;
            }
            n[k] = self.value(t);
            k += 1;
            let at = |i: usize| -> Point { ((n[i] * ex) as f32, (n[i + 1] * ey) as f32) };
            match (order, k) {
                ("M", 2) => p.move_to(at(0).0, at(0).1),
                ("L", 2) => p.line(at(0).0, at(0).1),
                ("Q", 4) => p.quad(at(0), at(2)),
                ("C", 6) => p.cubic(at(0), at(2), at(4)),
                ("G", 4) => p.arc_scaled((n[0] as f32, n[1] as f32), (ex as f32, ey as f32), turn(n[2]), turn(n[3])),
                (_, 6) => {}
                _ => continue,
            }
            k = 0;
        }
        let shade = flags.bytes().find_map(|c| match c {
            b'H' => Some(DARKER),
            b'I' => Some(LESS_DARK),
            b'J' => Some(LIGHTER),
            b'K' => Some(LESS_LIGHT),
            _ => None,
        });
        Some(GeomPath { shade: shade.unwrap_or(0.), ..p.end(!flags.contains('F'), !flags.contains('S')) })
    }
}

pub(crate) fn paths(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32, exact: bool) -> Option<Vec<GeomPath>> {
    let p = Preset::new(name, aj, w, h)?;
    Some(p.paths.split('|').filter_map(|t| p.path(t, exact)).collect())
}
/// Where the text goes (left, top, right and bottom), if the shape is in the table and has room.
pub fn text_area(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<[f32; 4]> {
    if matches!(name, "arc" | "blockArc") {
        return Some(arc_area(name == "blockArc", aj, w, h));
    }
    let p = Preset::area(name, aj, w, h).or_else(|| Preset::new(name, aj, w, h))?;
    let mut n = p.area.split(' ').map(|t| p.value(t) as f32);
    let a = [n.next()?, n.next()?, n.next()?, n.next()?];
    let inside = |x: f32, top: f32| (-top..=2. * top).contains(&x);
    (a[2] - a[0] > 1. && a[3] - a[1] > 1. && inside(a[0], w) && inside(a[2], w) && inside(a[1], h) && inside(a[3], h)).then_some(a)
}

/// The box around an arc, or around the ring of a block arc.
fn arc_area(ring: bool, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> [f32; 4] {
    let angle = |k: &str, usual: f32| aj(k).filter(|v| v.is_finite()).unwrap_or(usual).clamp(0., 21_599_999.) / 60_000.;
    let (from, to) = if ring { (angle("adj1", 10_800_000.), angle("adj2", 0.)) } else { (angle("adj1", 16_200_000.), angle("adj2", 0.)) };
    let thick = if ring { w.min(h) * aj("adj3").filter(|v| v.is_finite()).unwrap_or(25_000.).clamp(0., 50_000.) / 100_000. } else { 0. };
    let sweep = (to - from).rem_euclid(360.);
    let mut o = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (rx, ry) in [(w / 2., h / 2.), (w / 2. - thick, h / 2. - thick)] {
        let corners = [0f32, 90., 180., 270.].into_iter().filter(|a| (a - from).rem_euclid(360.) <= sweep);
        for a in corners.chain([from, to]) {
            // An angle is as it is seen, not that of the circle before it was squashed.
            let (sin, cos) = a.to_radians().sin_cos();
            let t = (rx * sin).atan2(ry * cos);
            let (x, y) = (w / 2. + rx * t.cos(), h / 2. + ry * t.sin());
            o = [o[0].min(x), o[1].min(y), o[2].max(x), o[3].max(y)];
        }
    }
    o
}

/// Where the text goes in any preset, `w` by `h`: left, top, right and bottom.
pub fn text_box(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> [f32; 4] {
    text_area(name, aj, w, h).unwrap_or([0., 0., w, h])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names() -> Vec<&'static str> {
        lines(TABLE).into_keys().collect()
    }
    #[test]
    fn every_shape_of_the_table_is_drawn() {
        for n in names() {
            let v = crate::geometry::preset(n, &|_| None, 200., 140.).unwrap();
            let p: Vec<_> = v.iter().flat_map(|g| &g.contours).flat_map(|c| &c.0).collect();
            assert!(p.len() > 1, "{n}");
            // Only the callouts leave their box by much.
            let out = if n.contains("allout") { 150. } else { 45. };
            assert!(p.iter().all(|q| (-out..=200. + out).contains(&q.0) && (-out..=140. + out).contains(&q.1)), "{n}: {p:?}");
        }
        let gear = crate::geometry::preset("gear6", &|_| None, 200., 200.).unwrap();
        assert!(gear[0].contours[0].0.len() > 24 && gear[0].fill && gear[0].line);
    }
    /// Points of some outlines that other programs draw from the same definitions, in a shape of 200 by 100.
    #[test]
    fn outlines_are_those_of_the_standard() {
        let all = |n: &str, v: f32| -> Vec<Point> { crate::geometry::preset(n, &|_| Some(v).filter(|v| *v != 0.), 200., 100.).unwrap().iter().flat_map(|g| &g.contours).flat_map(|c| c.0.clone()).collect() };
        let shapes: &[(&str, f32, &[Point])] = &[
            // Two arcs on each side, the first one downwards.
            ("flowChartPunchedTape", 0., &[(0., 10.), (50., 20.), (150., 0.), (200., 90.)]),
            ("irregularSeal1", 0., &[(134.46, 0.), (78.56, 100.)]),
            ("irregularSeal2", 0., &[(136.94, 0.), (45.53, 100.)]),
            ("decagon", 0., &[(0., 50.), (130.9, 0.)]),
            ("dodecagon", 0., &[(73.2, 0.), (0., 36.6)]),
            // The bar goes from corner to corner, and is as thick as the ring.
            ("noSmoking", 0., &[(0., 50.), (100., 0.)]),
            // The disc grows when the value does not, and the rays get to its edge.
            ("sun", 12_500., &[(25., 50.), (0., 50.), (170.7, 14.64)]),
            ("sun", 40_000., &[(80., 50.)]),
            ("moon", 0., &[(0., 50.), (100., 50.)]),
            // Their lines inside.
            ("flowChartOr", 0., &[(100., 0.), (100., 100.), (0., 50.), (200., 50.)]),
            ("flowChartSummingJunction", 0., &[(29.29, 14.64), (170.71, 85.36)]),
            // The stripes of its tail.
            ("stripedRightArrow", 0., &[(3.125, 25.), (6.25, 25.), (12.5, 25.), (15.625, 25.)]),
            // As much as there is room for.
            ("rightArrowCallout", 90_000., &[(110., 0.), (110., 100.), (200., 50.)]),
            ("quadArrow", 90_000., &[(0., 50.), (100., 0.), (100., 100.)]),
        ];
        for (name, value, points) in shapes {
            let v = all(name, *value);
            for q in *points {
                assert!(v.iter().any(|p| (p.0 - q.0).hypot(p.1 - q.1) < 1.5), "{name} {value}: {q:?} is not in {v:?}");
            }
        }
        // More than a turn is a whole one, not what is left of it.
        let pie = crate::geometry::preset("pie", &|k| Some(if k == "adj1" { 0. } else { 24_300_000. }), 200., 100.).unwrap();
        assert!(pie[0].contours[0].0.iter().any(|p| p.0 < 1.));
    }
    #[test]
    fn odd_sizes_and_values_do_no_harm() {
        for n in lines(AREAS).into_keys().chain(["arc", "blockArc"]) {
            for (w, h) in [(0., 0.), (0., 50.), (1e6, 1.), (1., 1e6)] {
                for a in [-9e9, 0., 9e9, f32::NAN] {
                    assert!(text_box(n, &|_| Some(a), w, h).iter().all(|v| v.is_finite()), "{n}");
                }
            }
        }
        for n in names() {
            for (w, h) in [(0., 0.), (0., 50.), (1e6, 1.), (1., 1e6)] {
                for a in [-9e9, 0., 9e9] {
                    let v = paths(n, &|_| Some(a), w, h, false).unwrap();
                    assert!(v.iter().flat_map(|g| &g.contours).flat_map(|c| &c.0).all(|p| p.0.is_finite() && p.1.is_finite()), "{n}");
                    text_area(n, &|_| Some(a), w, h);
                }
            }
        }
    }
    /// As parts of the box, as LibreOffice writes them for the presets of Office (`draw:text-areas`).
    #[test]
    fn text_goes_where_libreoffice_says() {
        let wide = (300., 150.);
        let tall = (150., 300.);
        for (name, values, (w, h), wanted) in [
            ("rightArrow", "adj1=80000,adj2=50000", wide, [0., 0.1, 0.8, 0.9]),
            ("rightArrow", "adj1=20000,adj2=50000", wide, [0., 0.4, 0.95, 0.6]),
            ("leftArrow", "adj1=80000,adj2=80000", wide, [0.32, 0.1, 1., 0.9]),
            ("downArrow", "adj1=20000,adj2=20000", wide, [0.4, 0., 0.6, 0.96]),
            ("upArrow", "adj1=80000,adj2=80000", wide, [0.1, 0.64, 0.9, 1.]),
            ("plus", "adj=10000", wide, [0., 0.1, 1., 0.9]),
            ("plus", "adj=10000", tall, [0.1, 0., 0.9, 1.]),
            ("sun", "", wide, [0.323, 0.323, 0.677, 0.677]),
            ("sun", "adj=10000", wide, [0.235, 0.235, 0.765, 0.765]),
            ("hexagon", "", wide, [0.125, 0.125, 0.875, 0.875]),
            ("hexagon", "", tall, [0.167, 0.167, 0.833, 0.833]),
            ("star5", "adj=7639", wide, [0.424, 0.484, 0.576, 0.637]),
            ("triangle", "adj=80000", wide, [0.4, 0.5, 0.9, 1.]),
            ("roundRect", "adj=16667", wide, [0.024, 0.049, 0.976, 0.951]),
            ("leftRightArrow", "", wide, [0.125, 0.25, 0.875, 0.75]),
            ("rightArrowCallout", "", wide, [0., 0., 0.65, 1.]),
            ("arc", "", wide, [0.5, 0., 1., 0.5]),
            ("blockArc", "adj1=17280000,adj2=0,adj3=40000", wide, [0.516, 0.006, 1., 0.5]),
        ] {
            let adjust = |k: &str| values.split(',').filter_map(|a| a.split_once('=')).find(|a| a.0 == k).and_then(|a| a.1.parse().ok());
            let a = text_box(name, &adjust, w, h);
            let a = [a[0] / w, a[1] / h, a[2] / w, a[3] / h];
            assert!(a.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.004), "{name} {values} {w}: {a:?}, {wanted:?}");
        }
    }
    #[test]
    fn text_goes_where_the_shape_says() {
        let a = text_area("ribbon2", &|_| None, 200., 120.).unwrap();
        assert!((a[0] - 50.).abs() < 1. && (a[2] - 150.).abs() < 1. && a[1] == 0. && (a[3] - 100.).abs() < 1., "{a:?}");
        assert!(text_area("rect", &|_| None, 200., 120.).is_none());
    }
}
