//! Dimension lines (ODG `draw:measure`): a line shape that carries `measure` in its ODF extension
//! is drawn with a tick across each end and its length, in the scale and unit of the drawing, along it.
use ooxml::drawing_scale::{LENGTH, MeasureLetters, MeasureLook, MeasurePlace, Scale};
use render::{Color, Command, Dash, Fonts};
use ooxml::xml::Node;

/// How it says its length, if the shape is a dimension line: one made a curve is no longer.
pub(crate) fn of(shape: &Node) -> Option<MeasureLook> {
    if !shape.is("cxnSp") {
        return None;
    }
    crate::layers::odf_ext(shape)?.attr("measure").map(MeasureLook::read)
}
pub(crate) fn is_measure(shape: &Node) -> bool {
    of(shape).is_some()
}

/// The letters it says it with, if they are not the usual ones.
pub(crate) fn letters(shape: &Node) -> Option<MeasureLetters> {
    crate::layers::odf_ext(shape)?.attr("figures").and_then(MeasureLetters::read)
}
/// What is written beside the length, or instead of it.
pub(crate) fn words(shape: &Node) -> Option<String> {
    crate::layers::odf_ext(shape)?.attr("beside").map(|w| w.chars().take(1000).collect())
}
/// What the lines towards the measured points leave before them, and go past the line.
const GAP: f32 = 72. / 25.4;
const OVER: f32 = 2. * GAP;

/// The line that measures from `a` to `b`, in page points, in one or two pieces, with what goes
/// around it: ticks, or lines towards the points it measures, and the length along it. `turned` are the
/// degrees that its shape is turned.
pub(crate) fn lay_out(a: (f32, f32), b: (f32, f32), turned: f32, width: f32, color: Color, scale: Scale, look: &MeasureLook, (letters, words): (Option<MeasureLetters>, Option<String>), f: &mut Fonts) -> (Vec<(Vec<(f32, f32)>, bool)>, Vec<Command>) {
    let mut o = vec![];
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 0.5 {
        return (vec![(vec![a, b], false)], o);
    }
    let (ux, uy) = (dx / len, dy / len);
    // Reading left to right (or bottom to top); the text and the ticks' "up" side follow it.
    // It is what is seen that counts: all of it is turned later with its shape.
    let (sin, cos) = turned.to_radians().sin_cos();
    let (sx, sy) = (ux * cos - uy * sin, ux * sin + uy * cos);
    let (rx, ry) = if sx < -1e-3 || (sx.abs() <= 1e-3 && sy > 0.) { (-ux, -uy) } else { (ux, uy) };
    let (nx, ny) = (ry, -rx);
    let mut line = |p: (f32, f32), (x, y): (f32, f32), from: f32, to: f32| o.push(Command::Line { x0: p.0 + x * from, y0: p.1 + y * from, x1: p.0 + x * to, y1: p.1 + y * to, thickness: width.max(0.5), color, dash: Dash::Solid });
    let d = look.distance;
    if d == 0. {
        for p in [a, b] {
            line(p, (nx, ny), -6., 6.);
        }
    } else {
        let side = (uy * d.signum(), -ux * d.signum());
        for p in [a, b] {
            line(p, side, GAP.min(d.abs()), d.abs() + OVER);
        }
    }
    let off = |p: (f32, f32)| (p.0 + uy * d, p.1 - ux * d);
    let (a, b) = (off(a), off(b));
    let letters = letters.unwrap_or_else(|| MeasureLetters::usual(color));
    let size = letters.size;
    let face = f.find(&letters.font, letters.bold, letters.italic);
    let label = scale.label(len, look);
    let label = words.map_or(label.clone(), |w| w.replace(LENGTH, &label).replace('\u{2029}', " "));
    let shape = f.shape_text(&face, &if letters.capitals { label.to_uppercase() } else { label });
    let w = shape.width * size;
    let (mx, my) = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let room = w / 2. + 3.;
    // A line too short for it keeps it above.
    let place = if look.place == MeasurePlace::Middle && len < 2. * room + 24. { MeasurePlace::Above } else { look.place };
    let up = match place {
        // Over it by what the letters go down.
        MeasurePlace::Above => size * 0.21 + 0.9 + width / 2.,
        MeasurePlace::Middle => -size * 0.32,
        MeasurePlace::Below => -(size * 0.75 + 3. + width / 2.),
    };
    let (x, y) = (mx - rx * w / 2. + nx * up, my - ry * w / 2. + ny * up);
    o.push(Command::Text { x, y, size, color: letters.color.unwrap_or(0), shape, rotation: -ry.atan2(rx).to_degrees() });
    let pieces = match place {
        MeasurePlace::Middle => vec![(vec![a, (mx - ux * room, my - uy * room)], false), (vec![(mx + ux * room, my + uy * room), b], false)],
        _ => vec![(vec![a, b], false)],
    };
    (pieces, o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_and_ticks() {
        let mut f = Fonts::default();
        let usual = MeasureLook::default();
        let (v, o) = lay_out((0., 100.), (170.08, 100.), 0., 1., 0x000000, Scale::default(), &usual, (None, None), &mut f);
        assert_eq!(v, [(vec![(0., 100.), (170.08, 100.)], false)]);
        assert_eq!(o.iter().filter(|x| matches!(x, Command::Line { .. })).count(), 2);
        let Some(Command::Text { y, rotation, shape, .. }) = o.last() else { panic!() };
        assert!(*y < 100. && rotation.abs() < 0.01, "above the line, level");
        assert_eq!(shape.text.replace(',', "."), "6 cm");
        // A vertical one reads bottom to top, left of the line.
        let (_, o) = lay_out((50., 0.), (50., 100.), 0., 1., 0, Scale::read("1:50 m").unwrap(), &usual, (None, None), &mut f);
        let Some(Command::Text { x, rotation, shape, .. }) = o.last() else { panic!() };
        assert_eq!(shape.text.replace(',', "."), "1.76 m");
        assert!(*x < 50. && (rotation - 90.).abs() < 0.01, "{x} {rotation}");
    }
    /// A line turned is read as the same one drawn there, which is how it is saved.
    #[test]
    fn turned_it_is_still_read_from_the_left() {
        let mut f = Fonts::default();
        let mut at = |a, b, turned: f32| match lay_out(a, b, turned, 1., 0, Scale::default(), &MeasureLook::default(), (None, None), &mut f).1.last() {
            Some(Command::Text { rotation, .. }) => (rotation - turned).rem_euclid(360.),
            _ => panic!(),
        };
        // From up on the left to down on the right, a quarter of a turn clockwise.
        let (seen, saved) = (at((0., 0.), (200., 60.), 90.), at((130., -70.), (70., 130.), 0.));
        assert!((seen - saved).abs() < 0.01, "{seen} {saved}");
        let (seen, saved) = (at((0., 0.), (200., 60.), 180.), at((200., 60.), (0., 0.), 0.));
        assert!((seen - saved).abs() < 0.01, "{seen} {saved}");
    }
    #[test]
    fn away_from_what_it_measures() {
        let mut f = Fonts::default();
        let text = |o: &[Command]| match o.last() {
            Some(Command::Text { y, shape, .. }) => (*y, shape.text.to_string()),
            _ => panic!(),
        };
        let away = MeasureLook { decimals: 0, show_unit: false, place: MeasurePlace::Below, distance: 30., ..Default::default() };
        // Rightwards it goes above, and downwards to the right, as in LibreOffice.
        let (v, o) = lay_out((0., 100.), (170.08, 100.), 0., 1., 0, Scale::default(), &away, (None, None), &mut f);
        assert_eq!(v, [(vec![(0., 70.), (170.08, 70.)], false)]);
        assert!(text(&o).0 > 70. && text(&o).1 == "6");
        let Command::Line { y0, y1, .. } = o[0] else { panic!() };
        assert!(y0 < 100. && y0 > 95. && y1 < 70., "{y0} {y1}");
        let (v, _) = lay_out((0., 0.), (0., 100.), 0., 1., 0, Scale::default(), &away, (None, None), &mut f);
        assert_eq!(v[0].0[0], (30., 0.));
        // On the line, it is broken, unless there is no room.
        let middle = MeasureLook { place: MeasurePlace::Middle, ..Default::default() };
        let (v, _) = lay_out((0., 100.), (170.08, 100.), 0., 1., 0, Scale::default(), &middle, (None, None), &mut f);
        assert!(v.len() == 2 && v[0].0[1].0 < v[1].0[0].0);
        assert_eq!(lay_out((0., 100.), (20., 100.), 0., 1., 0, Scale::default(), &middle, (None, None), &mut f).0.len(), 1);
    }
}
