//! Show frames of the transitions added after the first ones: uncover, split, dissolve, zoom and
//! shape (a circle). Each draws only what changes, by clipping, so a frame costs about one copy
//! of the slide.
use super::*;
use presentacion::transicion::{Dir, Tipo, Transicion};

/// Side of a dissolve block, in pixels.
const BLOCK: usize = 24;

/// Draws a frame of `t` at `k` (0 to 1); false if it is not one of these.
pub(super) fn frame(l: &mut Lienzo, m0: &Mapa, m1: &Mapa, t: &Transicion, k: f32) -> bool {
    let (w, h) = (m0.w as f32, m0.h as f32);
    let k = k.clamp(0., 1.);
    match t.tipo {
        Tipo::Uncover => {
            // The old slide moves towards `dir` and the new one is under it.
            let (ux, uy) = match t.dir {
                Dir::Izq => (-1., 0.),
                Dir::Der => (1., 0.),
                Dir::Arr => (0., -1.),
                Dir::Aba => (0., 1.),
            };
            l.volcar(0, 0, m1.w, m1.h, &m1.px);
            l.volcar((ux * w * k).round() as i32, (uy * h * k).round() as i32, m0.w, m0.h, &m0.px);
        }
        Tipo::Split => {
            let vertical = matches!(t.dir, Dir::Izq | Dir::Der);
            let fuera = matches!(t.dir, Dir::Der | Dir::Aba);
            let lado = if vertical { w } else { h };
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            // Out: a band from the middle; in: two bands from the edges.
            let bandas: Vec<(f32, f32)> = if fuera { vec![(lado * (1. - k) / 2., lado * k)] } else { vec![(0., lado * k / 2.), (lado * (1. - k / 2.), lado * k / 2.)] };
            for (a, b) in bandas {
                if vertical {
                    l.meter_recorte(a, 0., b, h);
                } else {
                    l.meter_recorte(0., a, w, b);
                }
                l.volcar(0, 0, m1.w, m1.h, &m1.px);
                l.sacar_recorte();
            }
        }
        Tipo::Dissolve => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            let (cols, filas) = (m0.w.div_ceil(BLOCK), m0.h.div_ceil(BLOCK));
            let umbral = (k * 65_536.) as u32;
            for f in 0..filas {
                for c in 0..cols {
                    if mezcla_bloque(c, f) < umbral {
                        l.meter_recorte((c * BLOCK) as f32, (f * BLOCK) as f32, BLOCK as f32, BLOCK as f32);
                        l.volcar(0, 0, m1.w, m1.h, &m1.px);
                        l.sacar_recorte();
                    }
                }
            }
        }
        Tipo::Zoom => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            let (zw, zh) = (((m1.w as f32) * k).round() as usize, ((m1.h as f32) * k).round() as usize);
            if zw > 0 && zh > 0 {
                let px = escalar(m1, zw, zh);
                l.volcar(((m1.w - zw) / 2) as i32, ((m1.h - zh) / 2) as i32, zw, zh, &px);
            }
        }
        Tipo::Shape => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            let (cx, cy) = (w / 2., h / 2.);
            let r = (cx * cx + cy * cy).sqrt() * k;
            let (y0, y1) = ((cy - r).floor().max(0.) as usize, ((cy + r).ceil() as usize).min(m1.h));
            for y in y0..y1 {
                let dy = y as f32 + 0.5 - cy;
                let hw = (r * r - dy * dy).max(0.).sqrt();
                if hw > 0. {
                    l.meter_recorte(cx - hw, y as f32, 2. * hw, 1.);
                    l.volcar(0, 0, m1.w, m1.h, &m1.px);
                    l.sacar_recorte();
                }
            }
        }
        _ => return false,
    }
    true
}

/// When a block appears in a dissolve, from 0 to 65535: the same every frame.
fn mezcla_bloque(c: usize, f: usize) -> u32 {
    let mut x = (c as u32).wrapping_mul(0x9E37_79B1) ^ (f as u32).wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x & 0xFFFF
}
/// The image at another size, by its nearest pixels.
fn escalar(m: &Mapa, w: usize, h: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(w * h);
    let xs: Vec<usize> = (0..w).map(|x| (x * m.w / w).min(m.w - 1)).collect();
    for y in 0..h {
        let fila = (y * m.h / h).min(m.h - 1) * m.w;
        out.extend(xs.iter().map(|x| m.px[fila + x]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapa(c: u32) -> Mapa {
        Mapa { w: 64, h: 48, px: vec![c; 64 * 48] }
    }
    fn count(t: Tipo, dir: Dir, k: f32) -> usize {
        let (a, b) = (mapa(1), mapa(2));
        let mut px = vec![0u32; 64 * 48];
        let mut l = Lienzo::nuevo(&mut px, 64, 48);
        assert!(frame(&mut l, &a, &b, &Transicion { tipo: t, dir, ms: 500 }, k));
        px.iter().filter(|p| **p == 2).count()
    }

    #[test]
    fn new_transitions_go_from_old_to_new() {
        let todo = 64 * 48;
        for (t, d) in [(Tipo::Uncover, Dir::Izq), (Tipo::Split, Dir::Der), (Tipo::Split, Dir::Arr), (Tipo::Dissolve, Dir::Izq), (Tipo::Zoom, Dir::Izq), (Tipo::Shape, Dir::Izq)] {
            assert_eq!(count(t, d, 0.), 0, "{t:?} starts with the old slide");
            let mitad = count(t, d, 0.5);
            assert!(mitad > 0 && mitad < todo, "{t:?} {d:?} halfway: {mitad}");
            assert_eq!(count(t, d, 1.), todo, "{t:?} ends with the new slide");
        }
    }
}
