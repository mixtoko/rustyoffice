//! Dimension lines (ODG `draw:measure`): a line shape that carries `measure` in its ODF extension
//! is drawn with a tick across each end and its length, in centimetres, along it.
use dibujo::{Color, Fuentes, Orden, Patron};
use ooxml::xml::Nodo;

/// Whether the shape is a dimension line.
pub(crate) fn is_measure(shape: &Nodo) -> bool {
    crate::layers::odf_ext(shape).and_then(|o| o.atr("measure")).is_some()
}

/// Text of a length in points: centimetres with two decimals and a decimal comma, as LibreOffice
/// shows them in Spanish.
pub(crate) fn label(points: f32) -> String {
    format!("{:.2} cm", points / 72. * 2.54).replace('.', ",")
}

/// Ticks and length of the dimension line from `a` to `b`, in page points.
pub(crate) fn decorate(a: (f32, f32), b: (f32, f32), width: f32, color: Color, f: &mut Fuentes, o: &mut Vec<Orden>) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 0.5 {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    // Reading left to right (or bottom to top); the text and the ticks' "up" side follow it.
    let (rx, ry) = if ux < -1e-3 || (ux.abs() <= 1e-3 && uy > 0.) { (-ux, -uy) } else { (ux, uy) };
    let (nx, ny) = (ry, -rx);
    let tick = 6.;
    for p in [a, b] {
        o.push(Orden::Linea { x0: p.0 - nx * tick, y0: p.1 - ny * tick, x1: p.0 + nx * tick, y1: p.1 + ny * tick, grosor: width.max(0.5), color, patron: Patron::Continuo });
    }
    let tam = 10.;
    let cara = f.buscar("Carlito", false, false);
    let forma = f.formar(&cara, &label(len));
    let w = forma.ancho * tam;
    let (mx, my) = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let gap = 3. + width / 2.;
    let (x, y) = (mx - rx * w / 2. + nx * gap, my - ry * w / 2. + ny * gap);
    let giro = -ry.atan2(rx).to_degrees();
    o.push(Orden::Texto { x, y, tam, color, forma, giro });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_and_ticks() {
        assert_eq!(label(72. / 2.54 * 6.), "6,00 cm");
        let mut f = Fuentes::default();
        let mut o = vec![];
        decorate((0., 100.), (170.08, 100.), 1., 0x000000, &mut f, &mut o);
        assert_eq!(o.iter().filter(|x| matches!(x, Orden::Linea { .. })).count(), 2);
        let Some(Orden::Texto { y, giro, forma, .. }) = o.last() else { panic!() };
        assert!(*y < 100. && giro.abs() < 0.01, "above the line, level");
        assert_eq!(&*forma.texto, "6,00 cm");
        // A vertical one reads bottom to top, left of the line.
        let mut o = vec![];
        decorate((50., 0.), (50., 100.), 1., 0, &mut f, &mut o);
        let Some(Orden::Texto { x, giro, .. }) = o.last() else { panic!() };
        assert!(*x < 50. && (giro - 90.).abs() < 0.01, "{x} {giro}");
    }
}
