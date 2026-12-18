//! Emphasis and motion paths in the slideshow: drawing orders moved, turned or scaled around a
//! shape's centre, and how far into its click each effect is when some wait for others.
use dibujo::Orden;
use presentacion::animacion::{Animo, Efecto};

/// The drawing orders of a shape with every point passed through `f`. Text and rectangles
/// turn by `giro` degrees (counter-clockwise, as `Orden::Texto` counts them).
pub(super) fn transformar(ord: &[Orden], f: &dyn Fn((f32, f32)) -> (f32, f32), giro: f32) -> Vec<Orden> {
    ord.iter()
        .map(|o| match o {
            Orden::Rect { x, y, w, h, color } if giro != 0. => Orden::Poligono { puntos: [(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)].map(f).to_vec(), color: *color },
            Orden::Rect { x, y, w, h, color } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Orden::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color: *color }
            }
            Orden::Velo { x, y, w, h, color, alfa } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Orden::Velo { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color: *color, alfa: *alfa }
            }
            Orden::Linea { x0, y0, x1, y1, grosor, color, patron } => {
                let (a, b) = (f((*x0, *y0)), f((*x1, *y1)));
                Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: *grosor, color: *color, patron: *patron }
            }
            Orden::Poligono { puntos, color } => Orden::Poligono { puntos: puntos.iter().map(|p| f(*p)).collect(), color: *color },
            Orden::Figura(g) => {
                let mut g = g.clone();
                g.transformar(f);
                Orden::Figura(g)
            }
            Orden::Texto { x, y, tam, color, forma, giro: g } => {
                let p = f((*x, *y));
                // The size follows the scale: the distance between two moved points.
                let q = f((x + 1., *y));
                let k = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
                Orden::Texto { x: p.0, y: p.1, tam: tam * k, color: *color, forma: forma.clone(), giro: g + giro }
            }
            Orden::Imagen { x, y, w, h, datos, recorte } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Orden::Imagen { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), datos: datos.clone(), recorte: *recorte }
            }
            Orden::Recorte { x, y, w, h } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Orden::Recorte { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs() }
            }
            Orden::FinRecorte => Orden::FinRecorte,
        })
        .collect()
}

/// Moved by `(dx, dy)` page units.
pub(super) fn trasladar(ord: &[Orden], dx: f32, dy: f32) -> Vec<Orden> {
    transformar(ord, &|(x, y)| (x + dx, y + dy), 0.)
}

/// How long a click lasts: until its last effect is over, in milliseconds.
pub(super) fn largo(efectos: &[Animo]) -> u32 {
    efectos.iter().map(|a| a.ini_ms.saturating_add(a.dur_ms)).max().unwrap_or(0)
}
/// Progress of one effect, from 0 to 1, when the whole click (`total` ms) is at `k` (0 to 1).
pub(super) fn progreso(a: &Animo, k: f32, total: u32) -> f32 {
    let t = k * total as f32 - a.ini_ms as f32;
    if a.dur_ms <= 1 {
        return if t >= 0. { 1. } else { 0. };
    }
    (t / a.dur_ms as f32).clamp(0., 1.)
}

/// The orders of a shape as an emphasis or motion path draws them at progress `q`, around
/// `centro`; `(pw, ph)` is the page size.
pub(super) fn enfasis(ord: &[Orden], e: Efecto, q: f32, centro: (f32, f32), pw: f32, ph: f32) -> Vec<Orden> {
    let (cx, cy) = centro;
    match e {
        Efecto::Pulso => {
            let s = 1. + 0.08 * (q * std::f32::consts::PI).sin();
            transformar(ord, &|(x, y)| (cx + (x - cx) * s, cy + (y - cy) * s), 0.)
        }
        Efecto::Girar => {
            let a = q * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            // Clockwise on screen (y grows downwards); text counts the other way.
            transformar(
                ord,
                &|(x, y)| {
                    let (dx, dy) = (x - cx, y - cy);
                    (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
                },
                -a.to_degrees(),
            )
        }
        Efecto::Trayecto(x, y) => trasladar(ord, x as f32 / 1000. * pw * q, y as f32 / 1000. * ph * q),
        _ => ord.to_vec(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn mover_y_girar_ordenes() {
        let o = vec![Orden::Rect { x: 0., y: 0., w: 10., h: 10., color: 0 }];
        let m = trasladar(&o, 5., 2.);
        assert!(matches!(m[0], Orden::Rect { x, y, w, h, .. } if (x, y, w, h) == (5., 2., 10., 10.)));
        let g = enfasis(&o, Efecto::Girar, 0.25, (5., 5.), 100., 100.);
        let Orden::Poligono { puntos, .. } = &g[0] else { panic!() };
        // A quarter turn around (5, 5) takes the top left corner to the top right.
        assert!((puntos[0].0 - 10.).abs() < 1e-3 && (puntos[0].1 - 0.).abs() < 1e-3, "{puntos:?}");
        let t = enfasis(&o, Efecto::Trayecto(500, 0), 1., (5., 5.), 100., 100.);
        assert!(matches!(t[0], Orden::Rect { x, .. } if x == 50.));
        let a = Animo { id: 1, efecto: Efecto::Pulso, salida: false, inicio: Default::default(), fase: 1, ini_ms: 500, dur_ms: 500 };
        let b = Animo { ini_ms: 0, dur_ms: 1, ..a };
        assert_eq!(largo(&[a, b]), 1000);
        assert_eq!(progreso(&a, 0.25, 1000), 0.);
        assert_eq!(progreso(&a, 0.75, 1000), 0.5);
        // An appearance is all or nothing.
        assert_eq!(progreso(&b, 0., 1000), 1.);
    }
}
