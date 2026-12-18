//! Iconos del formato condicional y minigráficos, dibujados dentro de su celda.
use crate::Caja;
use dibujo::{Orden, Patron};
use hoja::minigraficos::{Clase, Grupo, Minigrafico};
use hoja::Libro;

const ROJO: u32 = 0xD63A2F;
const AMARILLO: u32 = 0xF0B323;
const VERDE: u32 = 0x3DA34B;
const GRIS: u32 = 0x8C8C8C;
const NEGRO: u32 = 0x262626;

fn circulo(o: &mut Vec<Orden>, cx: f32, cy: f32, r: f32, color: u32) {
    let puntos = (0..20).map(|i| {
        let a = i as f32 * std::f32::consts::TAU / 20.;
        (cx + r * a.cos(), cy + r * a.sin())
    });
    o.push(Orden::Poligono { puntos: puntos.collect(), color });
}
/// Quesito: la fracción `k` de un círculo, desde arriba y en el sentido del reloj.
fn quesito(o: &mut Vec<Orden>, cx: f32, cy: f32, r: f32, k: f32, color: u32) {
    let n = (24. * k).ceil().max(1.) as usize;
    let mut v = vec![(cx, cy)];
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k * i as f32 / n as f32;
        v.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    o.push(Orden::Poligono { puntos: v, color });
}
/// Flecha que apunta hacia `grados` (0 arriba, 90 derecha, 180 abajo).
fn flecha(o: &mut Vec<Orden>, cx: f32, cy: f32, s: f32, grados: f32, color: u32) {
    let forma = [(0., -0.5), (0.45, -0.02), (0.17, -0.02), (0.17, 0.5), (-0.17, 0.5), (-0.17, -0.02), (-0.45, -0.02)];
    let (sn, cs) = grados.to_radians().sin_cos();
    let puntos = forma.iter().map(|(x, y)| (cx + (x * cs - y * sn) * s, cy + (x * sn + y * cs) * s)).collect();
    o.push(Orden::Poligono { puntos, color });
}
fn raya(o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32), grosor: f32, color: u32) {
    o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor, color, patron: Patron::Continuo });
}
/// Aspa, exclamación o marca de verificación, en blanco o en su color.
fn simbolo(o: &mut Vec<Orden>, cx: f32, cy: f32, r: f32, cual: u8, color: u32) {
    let g = (r * 0.32).max(1.);
    match cual {
        0 => {
            raya(o, (cx - r * 0.45, cy - r * 0.45), (cx + r * 0.45, cy + r * 0.45), g, color);
            raya(o, (cx - r * 0.45, cy + r * 0.45), (cx + r * 0.45, cy - r * 0.45), g, color);
        }
        1 => {
            raya(o, (cx, cy - r * 0.6), (cx, cy + r * 0.15), g, color);
            o.push(Orden::Rect { x: cx - g / 2., y: cy + r * 0.38, w: g, h: g, color });
        }
        _ => {
            raya(o, (cx - r * 0.5, cy), (cx - r * 0.12, cy + r * 0.4), g, color);
            raya(o, (cx - r * 0.12, cy + r * 0.4), (cx + r * 0.55, cy - r * 0.45), g, color);
        }
    }
}

/// Icono `i` (0 el del valor más bajo) del conjunto `k` de `hoja::reglas::ICONOS`.
pub fn icono(o: &mut Vec<Orden>, k: u8, i: u8, b: Caja, px: f32) {
    let Some((nombre, n)) = hoja::reglas::ICONOS.get(k as usize).copied() else { return };
    let s = (b[3] - 4. * px).min(b[2] - 4. * px).min(16. * px * 1.25).max(0.);
    if s < 4. * px {
        return;
    }
    let (cx, cy, r) = (b[0] + 2. * px + s / 2., b[1] + b[3] / 2., s / 2.);
    let i = i.min(n - 1);
    let tres = [ROJO, AMARILLO, VERDE];
    match nombre {
        "3Arrows" | "3ArrowsGray" | "4Arrows" | "4ArrowsGray" | "5Arrows" | "5ArrowsGray" => {
            let angulos: &[f32] = match n {
                3 => &[180., 90., 0.],
                4 => &[180., 135., 45., 0.],
                _ => &[180., 135., 90., 45., 0.],
            };
            let color = if nombre.ends_with("Gray") {
                GRIS
            } else if i == 0 {
                ROJO
            } else if i == n - 1 {
                VERDE
            } else {
                AMARILLO
            };
            flecha(o, cx, cy, s, angulos[i as usize], color);
        }
        "3Flags" => {
            let c = tres[i as usize];
            o.push(Orden::Rect { x: cx - r * 0.6, y: cy - r * 0.8, w: (r * 0.15).max(px), h: r * 1.6, color: NEGRO });
            o.push(Orden::Poligono { puntos: vec![(cx - r * 0.45, cy - r * 0.8), (cx + r * 0.7, cy - r * 0.4), (cx - r * 0.45, cy)], color: c });
        }
        "3TrafficLights2" => {
            o.push(Orden::Rect { x: cx - r, y: cy - r, w: s, h: s, color: NEGRO });
            circulo(o, cx, cy, r * 0.72, tres[i as usize]);
        }
        "3TrafficLights1" => circulo(o, cx, cy, r * 0.9, tres[i as usize]),
        "4TrafficLights" => circulo(o, cx, cy, r * 0.9, [NEGRO, ROJO, AMARILLO, VERDE][i as usize]),
        "4RedToBlack" => circulo(o, cx, cy, r * 0.9, [NEGRO, GRIS, 0xF4A6A6, ROJO][i as usize]),
        "3Signs" => match i {
            0 => o.push(Orden::Poligono { puntos: vec![(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], color: ROJO }),
            1 => o.push(Orden::Poligono { puntos: vec![(cx, cy - r * 0.9), (cx + r, cy + r * 0.8), (cx - r, cy + r * 0.8)], color: AMARILLO }),
            _ => circulo(o, cx, cy, r * 0.9, VERDE),
        },
        "3Symbols" => {
            circulo(o, cx, cy, r * 0.95, tres[i as usize]);
            simbolo(o, cx, cy, r * 0.8, i, 0xFFFFFF);
        }
        "3Symbols2" => simbolo(o, cx, cy, r, i, tres[i as usize]),
        "4Rating" | "5Rating" => {
            // Cuatro barras de cobertura; se llenan según el valor.
            let llenas = if n == 4 { i + 1 } else { i };
            let w = s / 4.;
            for k in 0..4u8 {
                let h = s * (k as f32 + 1.) / 4.;
                let color = if k < llenas { 0x2F6EBA } else { 0xC9D6E8 };
                o.push(Orden::Rect { x: cx - r + k as f32 * w, y: cy + r - h, w: w - px, h, color });
            }
        }
        "5Quarters" => {
            circulo(o, cx, cy, r * 0.9, NEGRO);
            circulo(o, cx, cy, r * 0.9 - px.max(1.), 0xFFFFFF);
            if i > 0 {
                quesito(o, cx, cy, r * 0.9, i as f32 / 4., NEGRO);
            }
        }
        _ => {}
    }
}

/// Dibuja el minigráfico en la caja de su celda.
pub fn minigrafico(o: &mut Vec<Orden>, l: &Libro, actual: usize, m: &Minigrafico, b: Caja, px: f32, z: f32) {
    let v = m.valores(l, actual);
    let g: &Grupo = &m.grupo;
    let p = 3. * px;
    let (x0, y0, w, h) = (b[0] + p, b[1] + p, b[2] - 2. * p, b[3] - 2. * p);
    if v.is_empty() || w < 4. * px || h < 4. * px {
        return;
    }
    let nums: Vec<f64> = v.iter().flatten().copied().collect();
    if nums.is_empty() {
        return;
    }
    let (mut lo, mut hi) = nums.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(*x), a.1.max(*x)));
    let (alto, bajo) = (hi, lo);
    if g.clase == Clase::Columna {
        lo = lo.min(0.);
        hi = hi.max(0.);
    }
    lo = g.min.unwrap_or(lo);
    hi = g.max.unwrap_or(hi);
    let n = v.len();
    let y = |x: f64| -> f32 {
        if hi > lo {
            y0 + h - ((x.clamp(lo, hi) - lo) / (hi - lo)) as f32 * h
        } else {
            y0 + h / 2.
        }
    };
    let ultimo = v.iter().rposition(|x| x.is_some());
    let primero = v.iter().position(|x| x.is_some());
    // Color propio de los puntos señalados.
    let marca = |i: usize, x: f64| -> Option<u32> {
        (Some(i) == ultimo).then_some(g.ultimo).flatten()
            .or((Some(i) == primero).then_some(g.primero).flatten())
            .or((x == alto).then_some(g.alto).flatten())
            .or((x == bajo).then_some(g.bajo).flatten())
            .or((x < 0.).then_some(g.negativo).flatten())
    };
    o.push(Orden::Recorte { x: b[0], y: b[1], w: b[2], h: b[3] });
    match g.clase {
        Clase::Linea => {
            if let Some(e) = g.eje.filter(|_| lo < 0. && hi > 0.) {
                o.push(Orden::Rect { x: x0, y: y(0.), w, h: px, color: e });
            }
            let paso = if n > 1 { w / (n - 1) as f32 } else { 0. };
            let px_ = |i: usize| x0 + i as f32 * paso + if n == 1 { w / 2. } else { 0. };
            let grosor = (g.grosor * 96. / 72. * z).max(px);
            let mut antes: Option<(f32, f32)> = None;
            for (i, x) in v.iter().enumerate() {
                match x {
                    Some(x) => {
                        let q = (px_(i), y(*x));
                        if let Some(a) = antes {
                            raya(o, a, q, grosor, g.serie);
                        }
                        antes = Some(q);
                    }
                    None => antes = None,
                }
            }
            let t = (2.5 * px * z.max(1.)).max(2. * px);
            for (i, x) in v.iter().enumerate() {
                let Some(x) = x else { continue };
                if let Some(c) = marca(i, *x).or(g.marcadores) {
                    o.push(Orden::Rect { x: px_(i) - t, y: y(*x) - t, w: 2. * t, h: 2. * t, color: c });
                }
            }
        }
        Clase::Columna | Clase::Ganancia => {
            let ancho = w / n as f32;
            let barra = (ancho * 0.8).max(px);
            let cero = if g.clase == Clase::Ganancia { y0 + h / 2. } else { y(0.) };
            for (i, x) in v.iter().enumerate() {
                let Some(x) = *x else { continue };
                let (a, z) = if g.clase == Clase::Ganancia {
                    match x.partial_cmp(&0.) {
                        Some(std::cmp::Ordering::Greater) => (y0, cero),
                        Some(std::cmp::Ordering::Less) => (cero, y0 + h),
                        _ => continue,
                    }
                } else {
                    let t = y(x);
                    (t.min(cero), t.max(cero).max(t.min(cero) + px))
                };
                let color = marca(i, x).unwrap_or(g.serie);
                o.push(Orden::Rect { x: x0 + i as f32 * ancho + (ancho - barra) / 2., y: a, w: barra, h: z - a, color });
            }
            if let Some(e) = g.eje {
                o.push(Orden::Rect { x: x0, y: cero, w, h: px, color: e });
            }
        }
    }
    o.push(Orden::FinRecorte);
}
