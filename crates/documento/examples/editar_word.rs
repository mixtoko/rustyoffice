//! Edita en memoria copias de los documentos dados y comprueba que se guardan. Solo enseña recuentos.
use documento::{edicion::*, parrafos, Documento};
use std::time::Instant;

fn cuenta(d: &Documento) -> (usize, usize) {
    let (mut p, mut l) = (0, 0);
    for s in &d.secciones {
        parrafos(&s.bloques, &mut |x| {
            p += 1;
            l += x.logico().len()
        });
    }
    (p, l)
}
fn main() {
    for (k, f) in std::env::args_os().skip(1).enumerate() {
        let t = Instant::now();
        let Ok(b) = std::fs::read(f) else { continue };
        let mut e = match Editor::nuevo(b) {
            Ok(e) => e,
            Err(m) => {
                println!("#{k} no editable: {m}");
                continue;
            }
        };
        let abrir = t.elapsed();
        let antes = cuenta(&e.doc);
        let t = Instant::now();
        let r = e.bytes();
        let guardar = t.elapsed();
        let mut x = 88172645463325252u64 + k as u64;
        let mut azar = |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as u32
        };
        let mut s = e.inicio();
        let (mut bien, mut mal, mut peor) = (0, 0, 0f32);
        for i in 0..200 {
            for _ in 0..azar(30) {
                s.p = e.vecino(s.p, 1).unwrap_or(e.inicio().p);
            }
            let t = e.logico(s.p);
            let corte = |n: u32| (0..=n as usize).rev().find(|n| t.is_char_boundary(*n)).unwrap_or(0) as u32;
            let (a, b) = (corte(azar(t.len() as u32 + 1)), corte(azar(t.len() as u32 + 1)));
            let sel = (Sitio { i: a, ..s }, Sitio { i: b, ..s });
            let c = Instant::now();
            let r = match i % 7 {
                0 => e.escribir(sel, "prueba", &[]),
                1 => e.partir(sel),
                2 => e.formatear(sel, &[FormatoC::Negrita(true), FormatoC::Tam(13.)]),
                3 => e.borrar_junto(sel.0, -1, true),
                4 => e.parrafos_con(sel, &FormatoP::Lista(Some(i % 2 == 0))),
                5 => e.parrafos_con(sel, &FormatoP::Alin(documento::Alin::Centro)),
                _ => e.borrar(sel),
            };
            peor = peor.max(c.elapsed().as_secs_f32() * 1000.);
            match r {
                Ok(d) => {
                    s = d.1;
                    bien += 1
                }
                Err(_) => mal += 1,
            }
        }
        let g = e.bytes().map(|b| b.len());
        while e.deshacer(false).is_some() {}
        println!("#{k} abrir {abrir:.1?} guardar {guardar:.1?} sin tocar {} | {bien} bien {mal} rechazadas, peor {peor:.1} ms | editado {} | deshecho {}", r.is_ok(), g.map_or_else(|m| m, |n| format!("{n} bytes")), cuenta(&e.doc) == antes);
    }
}
