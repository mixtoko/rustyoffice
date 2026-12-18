//! Edits copies of the given documents in memory and checks that they save. Only shows counts.
use document::{edit::*, paragraphs, Document};
use std::time::Instant;

fn count(d: &Document) -> (usize, usize) {
    let (mut p, mut l) = (0, 0);
    for s in &d.sections {
        paragraphs(&s.blocks, &mut |x| {
            p += 1;
            l += x.logical().len()
        });
    }
    (p, l)
}
fn main() {
    for (k, f) in std::env::args_os().skip(1).enumerate() {
        let t = Instant::now();
        let Ok(b) = std::fs::read(f) else { continue };
        let mut e = match Editor::new(b) {
            Ok(e) => e,
            Err(m) => {
                println!("#{k} no editable: {m}");
                continue;
            }
        };
        let open = t.elapsed();
        let before = count(&e.doc);
        let t = Instant::now();
        let r = e.bytes();
        let save = t.elapsed();
        let mut x = 88172645463325252u64 + k as u64;
        let mut random = |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as u32
        };
        let mut s = e.start();
        let (mut ok, mut bad, mut worst) = (0, 0, 0f32);
        for i in 0..200 {
            for _ in 0..random(30) {
                s.p = e.neighbor(s.p, 1).unwrap_or(e.start().p);
            }
            let t = e.logical(s.p);
            let cut = |n: u32| (0..=n as usize).rev().find(|n| t.is_char_boundary(*n)).unwrap_or(0) as u32;
            let (a, b) = (cut(random(t.len() as u32 + 1)), cut(random(t.len() as u32 + 1)));
            let sel = (TextPos { i: a, ..s }, TextPos { i: b, ..s });
            let c = Instant::now();
            let r = match i % 7 {
                0 => e.write(sel, "prueba", &[]),
                1 => e.split(sel),
                2 => e.format_value(sel, &[CharFormat::Bold(true), CharFormat::Size(13.)]),
                3 => e.delete_forward(sel.0, -1, true),
                4 => e.paragraphs_with(sel, &ParaFormat::List(Some(i % 2 == 0))),
                5 => e.paragraphs_with(sel, &ParaFormat::Align(document::Align::Center)),
                _ => e.delete(sel),
            };
            worst = worst.max(c.elapsed().as_secs_f32() * 1000.);
            match r {
                Ok(d) => {
                    s = d.1;
                    ok += 1
                }
                Err(_) => bad += 1,
            }
        }
        let g = e.bytes().map(|b| b.len());
        while e.undo(false).is_some() {}
        println!("#{k} abrir {open:.1?} guardar {save:.1?} sin tocar {} | {ok} bien {bad} rechazadas, peor {worst:.1} ms | editado {} | deshecho {}", r.is_ok(), g.map_or_else(|m| m, |n| format!("{n} bytes")), count(&e.doc) == before);
    }
}
