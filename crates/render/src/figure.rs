//! Figures with several contours, fills of any kind and a stroke.
use crate::{Color, Patron};
use std::sync::Arc;
use swash::zeno::{Cap, Command, Join, PathBuilder, Stroke, Style, Vector};

/// Position (0 to 1), colour and opacity.
pub type Parada = (f32, Color, f32);
#[derive(Clone, Debug)]
pub enum Pintura {
    Liso(Color, f32),
    Lineal { a: (f32, f32), b: (f32, f32), paradas: Vec<Parada> },
    Radial { centro: (f32, f32), radio: f32, paradas: Vec<Parada> },
    /// The matrix takes the unit square to its place: x = m0·u + m2·v + m4, y = m1·u + m3·v + m5.
    Imagen { datos: Arc<Vec<u8>>, recorte: [f32; 4], m: [f32; 6], alfa: f32 },
}
#[derive(Clone, Copy, Debug)]
pub struct Trazo {
    pub grosor: f32,
    pub color: Color,
    pub alfa: f32,
    pub patron: Patron,
}
#[derive(Clone, Debug, Default)]
pub struct Figura {
    /// Points, and whether it is closed.
    pub contornos: Vec<(Vec<(f32, f32)>, bool)>,
    pub relleno: Option<Pintura>,
    pub trazo: Option<Trazo>,
}

impl Figura {
    /// Moves all the points.
    pub fn transformar(&mut self, f: &dyn Fn((f32, f32)) -> (f32, f32)) {
        self.contornos.iter_mut().flat_map(|c| &mut c.0).for_each(|p| *p = f(*p));
        match &mut self.relleno {
            Some(Pintura::Lineal { a, b, .. }) => (*a, *b) = (f(*a), f(*b)),
            Some(Pintura::Radial { centro, .. }) => *centro = f(*centro),
            Some(Pintura::Imagen { m, .. }) => {
                let (o, u, v) = (f((m[4], m[5])), f((m[0] + m[4], m[1] + m[5])), f((m[2] + m[4], m[3] + m[5])));
                *m = [u.0 - o.0, u.1 - o.1, v.0 - o.0, v.1 - o.1, o.0, o.1];
            }
            _ => {}
        }
    }
}

/// Colour and opacity at a position of the gradient.
pub fn en_parada(v: &[Parada], t: f32) -> (Color, f32) {
    let Some(i) = v.iter().position(|p| p.0 >= t) else { return v.last().map_or((0, 0.), |p| (p.1, p.2)) };
    if i == 0 {
        return (v[0].1, v[0].2);
    }
    let (a, b) = (v[i - 1], v[i]);
    let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1. };
    (ooxml::tema::mezclar(a.1, b.1, k as f64), a.2 + (b.2 - a.2) * k)
}

/// Outline of the stroke, to fill it with the non-zero rule.
pub(crate) fn contorno_de_trazo(c: &[(Vec<(f32, f32)>, bool)], grosor: f32, p: Patron) -> Vec<Vec<(f32, f32)>> {
    let mut ruta: Vec<Command> = vec![];
    for (v, cierra) in c {
        // Repeated points spoil the corners.
        let mut ant = None;
        for q in v.iter().filter(|q| q.0.is_finite() && q.1.is_finite()) {
            if ant.is_none() {
                ruta.move_to(Vector::new(q.0, q.1));
            } else if ant != Some(*q) {
                ruta.line_to(Vector::new(q.0, q.1));
            }
            ant = Some(*q);
        }
        if *cierra && ant.is_some() {
            ruta.close();
        }
    }
    let rayas = match p {
        Patron::Continuo => vec![],
        Patron::Puntos => vec![grosor, grosor],
        Patron::Rayas => vec![grosor * 4., grosor * 3.],
    };
    // With so many dashes they could not be told apart, and stroking them one by one would never finish.
    let largo: f64 = c.iter().flat_map(|(v, _)| v.windows(2)).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).filter(|x| x.is_finite()).sum();
    let rayas = if largo > 10_000. * rayas.iter().sum::<f32>() as f64 { vec![] } else { rayas };
    let mut s = Stroke::new(grosor);
    s.join(Join::Miter).cap(Cap::Butt).dash(&rayas, 0.);
    let mut fuera: Vec<Command> = vec![];
    swash::zeno::apply(&ruta[..], Style::Stroke(s), None, &mut fuera);
    let mut o: Vec<Vec<(f32, f32)>> = vec![];
    let curva = |o: &mut Vec<Vec<(f32, f32)>>, a: Vector, b: Vector, c: Vector| {
        let Some(u) = o.last_mut() else { return };
        let p = *u.last().unwrap_or(&(c.x, c.y));
        for i in 1..=4 {
            let t = i as f32 / 4.;
            let k = 1. - t;
            let e = [k * k * k, 3. * k * k * t, 3. * k * t * t, t * t * t];
            u.push((e[0] * p.0 + e[1] * a.x + e[2] * b.x + e[3] * c.x, e[0] * p.1 + e[1] * a.y + e[2] * b.y + e[3] * c.y));
        }
    };
    for c in fuera {
        match c {
            Command::MoveTo(p) => o.push(vec![(p.x, p.y)]),
            Command::LineTo(p) => {
                if let Some(u) = o.last_mut() {
                    u.push((p.x, p.y))
                }
            }
            Command::QuadTo(a, p) => curva(&mut o, a, a, p),
            Command::CurveTo(a, b, p) => curva(&mut o, a, b, p),
            Command::Close => {}
        }
    }
    o
}
