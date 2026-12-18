//! Outlines of the preset shapes (`prst`) that are neither rectangles nor ellipses.

/// Shapes whose outline is drawn here.
pub fn conocida(g: &str) -> bool {
    matches!(g, "roundRect" | "rightArrow" | "leftArrow" | "upArrow" | "downArrow" | "triangle" | "diamond" | "pentagon" | "hexagon" | "octagon" | "parallelogram" | "trapezoid" | "plus")
}

/// Points of the outline in a `w`×`h` box, clockwise.
pub fn contorno(g: &str, w: f32, h: f32) -> Vec<(f32, f32)> {
    let ss = w.min(h);
    match g {
        "roundRect" => {
            let r = ss / 6.;
            let mut v = vec![];
            for (cx, cy, a0) in [(w - r, r, -90f32), (w - r, h - r, 0.), (r, h - r, 90.), (r, r, 180.)] {
                for k in 0..=6 {
                    let a = (a0 + k as f32 * 15.).to_radians();
                    v.push((cx + r * a.cos(), cy + r * a.sin()));
                }
            }
            v
        }
        "rightArrow" | "leftArrow" => {
            let p = flecha(w, h, ss);
            if g == "leftArrow" { p.into_iter().map(|(x, y)| (w - x, y)).collect() } else { p }
        }
        "downArrow" | "upArrow" => {
            // The same arrow, turned: built in an h×w box and transposed.
            let p = flecha(h, w, ss);
            let p: Vec<(f32, f32)> = p.into_iter().map(|(x, y)| (y, x)).collect();
            if g == "upArrow" { p.into_iter().map(|(x, y)| (x, h - y)).collect() } else { p }
        }
        "triangle" => vec![(w / 2., 0.), (w, h), (0., h)],
        "diamond" => vec![(w / 2., 0.), (w, h / 2.), (w / 2., h), (0., h / 2.)],
        "pentagon" => vec![(w / 2., 0.), (w, h * 0.38), (w * 0.81, h), (w * 0.19, h), (0., h * 0.38)],
        "hexagon" => vec![(ss * 0.25, 0.), (w - ss * 0.25, 0.), (w, h / 2.), (w - ss * 0.25, h), (ss * 0.25, h), (0., h / 2.)],
        "octagon" => {
            let k = ss * 0.29;
            vec![(k, 0.), (w - k, 0.), (w, k), (w, h - k), (w - k, h), (k, h), (0., h - k), (0., k)]
        }
        "parallelogram" => vec![(ss * 0.25, 0.), (w, 0.), (w - ss * 0.25, h), (0., h)],
        "trapezoid" => vec![(ss * 0.25, 0.), (w - ss * 0.25, 0.), (w, h), (0., h)],
        "plus" => {
            let k = ss * 0.25;
            vec![(k, 0.), (w - k, 0.), (w - k, k), (w, k), (w, h - k), (w - k, h - k), (w - k, h), (k, h), (k, h - k), (0., h - k), (0., k), (k, k)]
        }
        _ => vec![(0., 0.), (w, 0.), (w, h), (0., h)],
    }
}

/// Arrow pointing right: shaft half as tall as the box, head as long as half the short side.
fn flecha(w: f32, h: f32, ss: f32) -> Vec<(f32, f32)> {
    let c = (w - ss * 0.5).max(0.);
    vec![(0., h * 0.25), (c, h * 0.25), (c, 0.), (w, h / 2.), (c, h), (c, h * 0.75), (0., h * 0.75)]
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn contornos_dentro_de_la_caja() {
        for g in ["roundRect", "rightArrow", "leftArrow", "upArrow", "downArrow", "triangle", "diamond", "pentagon", "hexagon", "octagon", "parallelogram", "trapezoid", "plus", "rect"] {
            let v = super::contorno(g, 100., 40.);
            assert!(v.len() >= 3 && v.iter().all(|(x, y)| (-0.01..=100.01).contains(x) && (-0.01..=40.01).contains(y)), "{g}");
        }
    }
}
