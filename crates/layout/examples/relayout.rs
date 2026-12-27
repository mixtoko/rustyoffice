//! Types and deletes at random in memory and checks that laying out again only what changed gives
//! the same as laying out everything. Only shows counts. ROUNDS=n edits per file (300); with
//! hundreds of pages each one takes about a second.
use document::edit::{Change, Editor, TextPos};
use std::time::Instant;

fn main() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    for (k, f) in std::env::args_os().skip(1).enumerate() {
        let Ok(mut e) = std::fs::read(f).map_err(|e| e.to_string()).and_then(Editor::new) else {
            println!("#{k} no editable");
            continue;
        };
        let mut f = render::Fonts::default();
        let (mut p, mut h) = layout::layout_editable(&e.doc, &mut f);
        e.take_change();
        let mut x = 88172645463325252u64 + k as u64;
        let mut random = |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as u32
        };
        let mut s = e.start();
        let (mut fast, mut whole, mut reading, mut bad) = (0, 0, 0, 0);
        let (mut t_rap, mut t_full) = (0f32, 0f32);
        for _ in 0..rounds {
            for _ in 0..random(40) {
                s.p = e.neighbor(s.p, 1).unwrap_or(e.start().p);
            }
            let t = e.logical(s.p);
            let i = (0..=random(t.len() as u32 + 1) as usize).rev().find(|n| t.is_char_boundary(*n)).unwrap_or(0) as u32;
            let c = TextPos { i, ..s };
            let r = match random(7) {
                6 => e.delete_forward(TextPos { i: 0, ..s }, -1, false),
                0 => e.delete_forward(c, -1, true),
                5 => e.split((c, c)),
                1 => e.write((c, c), &"texto largo que ocupa varias líneas ".repeat(1 + random(6) as usize), &[]),
                2 => e.undo(false).ok_or(String::new()),
                _ => e.write((c, c), "a", &[]),
            };
            if let Ok(r) = r {
                s = r.0;
            }
            let t = Instant::now();
            let change = e.take_change();
            let ok = match change {
                Change::Nothing | Change::Comments => continue,
                Change::Paragraph(a, b) | Change::Block(a, b) => layout::relayout(&e.doc, &mut f, a, b, &mut p, &mut h),
                Change::Split(a, b) => layout::relayout_split(&e.doc, &mut f, a, b, &mut p, &mut h),
                Change::Notes(..) | Change::End { .. } => false,
                Change::Join(a, b) => layout::relayout_join(&e.doc, &mut f, a, b, &mut p, &mut h),
                Change::All | Change::Story => {
                    reading += 1;
                    false
                }
            };
            let rap = t.elapsed().as_secs_f32() * 1000.;
            let t = Instant::now();
            let (q, g) = layout::layout_editable(&e.doc, &mut f);
            if ok {
                fast += 1;
                t_rap += rap;
                t_full += t.elapsed().as_secs_f32() * 1000.;
                bad += (p.len() != q.len() || p.iter().zip(&q).any(|(a, b)| format!("{a:?}") != format!("{b:?}"))) as u32;
            } else {
                whole += 1;
            }
            // Half of the time it carries on from the edited version, to see whether errors pile up.
            if !ok || random(8) == 0 {
                (p, h) = (q, g);
            }
        }
        println!("#{k} {} páginas: {fast} retocadas ({:.2} ms de media frente a {:.2}), {whole} enteras ({reading} por la lectura), {bad} distintas", p.len(), t_rap / fast.max(1) as f32, t_full / fast.max(1) as f32);
    }
}
