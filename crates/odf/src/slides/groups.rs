//! A group that is turned or flipped: a drawing has no such thing, so its shapes carry it.
use super::model::*;

/// Turns and flips the shapes of a group, already in slide measurements, as its box says.
pub(super) fn turn(v: &mut [Shape], g: &Rect) {
    if !g.fh && !g.fv && g.rot == 0. {
        return;
    }
    let center = (g.x as f64 + g.w as f64 / 2., g.y as f64 + g.h as f64 / 2.);
    each(v, center, g);
}
fn each(v: &mut [Shape], center: (f64, f64), g: &Rect) {
    for f in v {
        if let Kind::Group(v) = &mut f.kind {
            each(v, center, g);
            f.bbox = super::read_odp::box_of(v);
            continue;
        }
        let b = &mut f.bbox;
        let (w, h) = (b.w as f64, b.h as f64);
        let (mut x, mut y) = (b.x as f64 + w / 2. - center.0, b.y as f64 + h / 2. - center.1);
        if g.fh {
            (x, b.fh, b.rot) = (-x, !b.fh, -b.rot);
        }
        if g.fv {
            (y, b.fv, b.rot) = (-y, !b.fv, -b.rot);
        }
        // Glue points are where they are seen in the box.
        for p in &mut f.glue {
            if g.fh {
                p.1 = 1. - p.1;
            }
            if g.fv {
                p.2 = 1. - p.2;
            }
        }
        let (s, c) = g.rot.to_radians().sin_cos();
        b.rot = (b.rot + g.rot).rem_euclid(360.);
        b.x = (center.0 + x * c - y * s - w / 2.).round() as Emu;
        b.y = (center.1 + x * s + y * c - h / 2.).round() as Emu;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_carry_the_turn_of_their_group() {
        let one = |x, y| Shape { bbox: Rect { x, y, w: 20, h: 10, rot: 30., ..Default::default() }, glue: vec![(4, 0.25, 0.5)], ..Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] }) };
        let inner = Shape::fresh(Kind::Group(vec![one(180, 90)]));
        let mut v = vec![one(100, 100), inner];
        // Flipped side to side and turned a quarter, about (150, 100).
        turn(&mut v, &Rect { x: 100, y: 50, w: 100, h: 100, rot: 90., fh: true, fv: false });
        let a = v[0].bbox;
        assert_eq!((a.x, a.y, a.rot, a.fh, a.fv), (135, 135, 60., true, false));
        assert_eq!(v[0].glue[0].1, 0.75);
        let Kind::Group(w) = &v[1].kind else { panic!() };
        assert_eq!((w[0].bbox.x, w[0].bbox.y), (145, 55));
        assert_eq!((v[1].bbox.x, v[1].bbox.y), (145, 55));
    }
}
