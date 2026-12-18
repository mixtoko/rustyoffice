//! Types and deletes at random in memory and checks that laying out again only what changed gives
//! the same as laying out everything. Only shows counts.
use documento::edicion::{Cambio, Editor, Sitio};
use std::time::Instant;

fn main() {
    for (k, f) in std::env::args_os().skip(1).enumerate() {
        let Ok(mut e) = std::fs::read(f).map_err(|e| e.to_string()).and_then(Editor::nuevo) else {
            println!("#{k} no editable");
            continue;
        };
        let mut f = dibujo::Fuentes::default();
        let (mut p, mut h) = maquetacion::maquetar_editable(&e.doc, &mut f);
        e.tomar_cambio();
        let mut x = 88172645463325252u64 + k as u64;
        let mut azar = |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as u32
        };
        let mut s = e.inicio();
        let (mut rapidas, mut enteras, mut lectura, mut mal) = (0, 0, 0, 0);
        let (mut t_rap, mut t_ent) = (0f32, 0f32);
        for _ in 0..300 {
            for _ in 0..azar(40) {
                s.p = e.vecino(s.p, 1).unwrap_or(e.inicio().p);
            }
            let t = e.logico(s.p);
            let i = (0..=azar(t.len() as u32 + 1) as usize).rev().find(|n| t.is_char_boundary(*n)).unwrap_or(0) as u32;
            let c = Sitio { i, ..s };
            let r = match azar(6) {
                0 => e.borrar_junto(c, -1, true),
                5 => e.partir((c, c)),
                1 => e.escribir((c, c), &"texto largo que ocupa varias líneas ".repeat(1 + azar(6) as usize), &[]),
                2 => e.deshacer(false).ok_or(String::new()),
                _ => e.escribir((c, c), "a", &[]),
            };
            if let Ok(r) = r {
                s = r.0;
            }
            let t = Instant::now();
            let cambio = e.tomar_cambio();
            let bien = match cambio {
                Cambio::Nada | Cambio::Comentarios => continue,
                Cambio::Parrafo(a, b) => maquetacion::retocar(&e.doc, &mut f, a, b, &mut p, &mut h),
                Cambio::Partido(a, b) => maquetacion::retocar_partido(&e.doc, &mut f, a, b, &mut p, &mut h),
                Cambio::Todo => {
                    lectura += 1;
                    false
                }
            };
            let rap = t.elapsed().as_secs_f32() * 1000.;
            let t = Instant::now();
            let (q, g) = maquetacion::maquetar_editable(&e.doc, &mut f);
            if bien {
                rapidas += 1;
                t_rap += rap;
                t_ent += t.elapsed().as_secs_f32() * 1000.;
                mal += (p.len() != q.len() || p.iter().zip(&q).any(|(a, b)| format!("{a:?}") != format!("{b:?}"))) as u32;
            } else {
                enteras += 1;
            }
            // Half of the time it carries on from the edited version, to see whether errors pile up.
            if !bien || azar(8) == 0 {
                (p, h) = (q, g);
            }
        }
        println!("#{k} {} páginas: {rapidas} retocadas ({:.2} ms de media frente a {:.2}), {enteras} enteras ({lectura} por la lectura), {mal} distintas", p.len(), t_rap / rapidas.max(1) as f32, t_ent / rapidas.max(1) as f32);
    }
}
