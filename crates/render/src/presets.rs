//! The preset shapes that need many formulas, read from a table of the definitions of the standard.
//!
//! A line of `presets.txt` is `name|adjust values|formulas|text area|path|path...`. The operands of
//! a formula are numbers, `w`, `h`, `$n` (an adjust value) and `gn` (a previous formula), and
//! a path is `flags;its own size;orders`. The flags are `F`, not filled, `S`, not outlined, and
//! `H`, `I`, `J` or `K`, how dark or light its fill is.
use crate::geometry::{formula, turn, GeomPath, Pen, Point, DARKER, LESS_DARK, LESS_LIGHT, LIGHTER};
use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("presets.txt");

struct Preset {
    area: &'static str,
    paths: &'static str,
    adjust: Vec<f64>,
    guides: Vec<f64>,
    size: (f64, f64),
}
impl Preset {
    fn new(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Preset> {
        // Every shape that is drawn asks, and most are not here.
        static LINES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
        let line = LINES.get_or_init(|| TABLE.lines().filter_map(|l| l.split_once('|')).collect()).get(name)?;
        let mut t = line.splitn(4, '|');
        let (adjust, formulas, area, paths) = (t.next()?, t.next()?, t.next()?, t.next()?);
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
    if let Some(a) = common_area(name, aj, w, h) {
        return Some(a);
    }
    let p = Preset::new(name, aj, w, h)?;
    let mut n = p.area.split(' ').map(|t| p.value(t) as f32);
    let a = [n.next()?, n.next()?, n.next()?, n.next()?];
    let inside = |x: f32, top: f32| (-top..=2. * top).contains(&x);
    (a[2] - a[0] > 1. && a[3] - a[1] > 1. && inside(a[0], w) && inside(a[2], w) && inside(a[1], h) && inside(a[3], h)).then_some(a)
}

/// That of the shapes that are drawn without the table, as Office has it.
fn common_area(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<[f32; 4]> {
    let s = w.min(h);
    if s <= 0. {
        return None;
    }
    let a = |k: &str, usual: f32, most: f32| aj(k).or(if k == "adj1" { aj("adj") } else { None }).unwrap_or(usual).clamp(0., most) / 100_000.;
    let one = |usual: f32, most: f32| a("adj1", usual, most) * s;
    // The same on the four sides.
    let all = |m: f32| [m, m, w - m, h - m];
    // Parts of the box: left, top, right and bottom.
    let part = |l: f32, t: f32, r: f32, b: f32| [w * l, h * t, w * r, h * b];
    // An arrow to the right, `l` long and `t` thick: where its text ends.
    let arrow = |l: f32, t: f32| {
        let (thick, head) = (a("adj1", 50_000., 100_000.), a("adj2", 50_000., 100_000. * l / s) * s);
        (t * (1. - thick) / 2., l - head + head * thick)
    };
    Some(match name {
        "octagon" => all(one(29_289., 50_000.) / 2.),
        "plus" => all(one(25_000., 50_000.)),
        "bevel" | "frame" => all(one(12_500., 50_000.)),
        "plaque" => all(one(16_667., 50_000.) * 0.70711),
        "cube" => { let d = one(25_000., 100_000.); [0., d, w - d, h] }
        "can" => { let d = one(25_000., 50_000. * h / s); [0., d, w, h - d / 2.] }
        "foldedCorner" => [0., 0., w, h - one(16_667., 50_000.)],
        "homePlate" => [0., 0., w - one(50_000., 100_000. * w / s) / 2., h],
        "rightArrow" => { let (t, r) = arrow(w, h); [0., t, r, h - t] }
        "leftArrow" => { let (t, r) = arrow(w, h); [w - r, t, w, h - t] }
        "downArrow" => { let (l, b) = arrow(h, w); [l, 0., w - l, b] }
        "upArrow" => { let (l, b) = arrow(h, w); [l, h - b, w - l, h] }
        "pentagon" => part(0.191, 0.236, 0.809, 1.),
        "star4" if aj("adj").is_none() => part(0.4116, 0.4116, 0.5884, 0.5884),
        "star5" if aj("adj").is_none() => part(0.309, 0.382, 0.691, 0.764),
        "star6" if aj("adj").is_none() => part(0.167, 0.25, 0.833, 0.75),
        "sun" | "flowChartSort" | "flowChartCollate" => part(0.25, 0.25, 0.75, 0.75),
        "lightningBolt" => part(0.405, 0.344, 0.644, 0.661),
        "flowChartManualOperation" => part(0.2, 0., 0.8, 1.),
        "flowChartOffpageConnector" => part(0., 0., 1., 0.8),
        "flowChartPunchedCard" => part(0., 0.2, 1., 1.),
        "flowChartPunchedTape" => part(0., 0.2, 1., 0.8),
        "flowChartInternalStorage" => part(0.125, 0.125, 1., 1.),
        "flowChartOnlineStorage" | "flowChartDisplay" => part(0.167, 0., 0.833, 1.),
        "flowChartMagneticDisk" => part(0., 0.333, 1., 0.833),
        "flowChartMagneticDrum" => part(0.167, 0., 0.667, 1.),
        "flowChartOr" | "flowChartSummingJunction" | "flowChartMagneticTape" | "noSmoking" => part(0.146, 0.146, 0.854, 0.854),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names() -> Vec<&'static str> {
        TABLE.lines().filter_map(|l| l.split('|').next()).collect()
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
    #[test]
    fn odd_sizes_and_values_do_no_harm() {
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
    #[test]
    fn text_goes_where_the_shape_says() {
        let a = text_area("ribbon2", &|_| None, 200., 120.).unwrap();
        assert!((a[0] - 50.).abs() < 1. && (a[2] - 150.).abs() < 1. && a[1] == 0. && (a[3] - 100.).abs() < 1., "{a:?}");
        assert!(text_area("rect", &|_| None, 200., 120.).is_none());
    }
}
