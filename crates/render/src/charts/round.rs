//! Pies and rings.
use super::*;
use std::f32::consts::{PI, TAU};

/// Angles (in turns) of each slice; they add up to 1.
pub fn pie_slices(s: &Series) -> Vec<f64> {
    let v: Vec<f64> = s.values.iter().map(|v| v.unwrap_or(0.).abs()).collect();
    let tot: f64 = v.iter().sum();
    if tot > 0. && tot.is_finite() { v.iter().map(|x| x / tot).collect() } else { vec![] }
}

pub(super) fn draw(d: &mut D, g: &Chart, q: &Group, a: Area) {
    let stub = q.kind == Kind::Circular { stub: true };
    // A pie shows one series; a ring, one inside another.
    let shown: Vec<&Series> = q.series.iter().take(if stub { 50 } else { 1 }).collect();
    if shown.is_empty() {
        return;
    }
    let outside = |s: &Series| !stub && s.labels.any() && s.labels.pos == Some(LabelPos::Outside);
    let mut r = a.w.min(a.h) / 2. * 0.92;
    let inks: Vec<Inks> = shown.iter().map(|s| Inks::new(d, s, &g.font)).collect();
    let texts: Vec<Vec<String>> = shown.iter().map(|s| texts(s)).collect();
    if shown.iter().any(|s| outside(s)) {
        let ink = inks[0].of(usize::MAX);
        let wide = texts[0].iter().map(|t| d.size(t, ink).0).fold(0., f32::max).min(a.w * 0.25);
        let lines = texts[0].iter().map(|t| t.matches('\n').count()).max().unwrap_or(0) as f32;
        r = (a.h / 2. - ink.t * (1.6 + lines * 1.2)).min(a.w / 2. - wide - ink.t * 0.6).max(r * 0.3).min(r);
    }
    // Those that are pulled out need room.
    let away = |s: &Series, i: usize| s.point_explosion.iter().find(|p| p.0 == i).map_or(s.explosion, |p| p.1) as f32 / 100.;
    let most = shown.last().map_or(0., |s| s.point_explosion.iter().map(|p| p.1).max().unwrap_or(0).max(s.explosion) as f32 / 100.);
    r /= 1. + most;
    let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
    let hole = if stub { r * q.hole as f32 / 100. } else { 0. };
    let ring = (r - hole) / shown.len() as f32;
    let turn = if q.counterclockwise { -1. } else { 1. };
    for (nth, s) in shown.iter().enumerate() {
        let k2 = if q.inwards { shown.len() - 1 - nth } else { nth };
        let (ri, r) = (hole + ring * k2 as f32, hole + ring * (k2 + 1) as f32);
        // Only the outer ring can be pulled out.
        let last = k2 == shown.len() - 1;
        let mut begin = q.angle.to_radians() - PI / 2.;
        for (i, k) in pie_slices(s).into_iter().enumerate() {
            let angle = k as f32 * TAU;
            if angle <= 0. {
                continue;
            }
            let mid = begin + turn * angle / 2.;
            let e = if last { away(s, i) * r } else { 0. };
            let (cx, cy) = if e == 0. { (cx, cy) } else { (cx + e * mid.cos(), cy + e * mid.sin()) };
            let n = ((angle * r / 4.).ceil() as usize).clamp(2, 200);
            let point = |t: f32, r: f32| (cx + r * t.cos(), cy + r * t.sin());
            let mut p: Vec<_> = (0..=n).map(|j| point(begin + turn * angle * j as f32 / n as f32, r)).collect();
            if ri > 0. {
                p.extend((0..=n).rev().map(|j| point(begin + turn * angle * j as f32 / n as f32, ri)));
            } else {
                p.push((cx, cy));
            }
            let b1 = p[0];
            let c = s.point_color(i).unwrap_or_else(|| g.palette(i));
            if !s.is_hollow(i) {
                d.o.push(Command::Polygon { points: p, color: c });
                let b2 = if ri > 0. { point(begin, ri) } else { (cx, cy) };
                d.line(b2.0, b2.1, b1.0, b1.1, 1., 0xFFFFFF);
            }
            let l = s.point_labels.iter().find(|p| p.0 == i).map_or(Some(&s.labels), |p| p.1.as_ref());
            if let (Some(l), Some(t)) = (l.filter(|l| l.any()), texts[nth].get(i).filter(|t| !t.is_empty())) {
                let ink = inks[nth].of(i);
                let out = !stub && l.pos == Some(LabelPos::Outside);
                if out {
                    let m = point(mid, r + ink.t * 0.7);
                    let side = (0.5 - mid.cos() * 0.9).clamp(0., 1.);
                    // Several lines grow away from the pie.
                    let grow = ink.t * 0.6 * t.matches('\n').count() as f32 * mid.sin();
                    d.block(t, m.0, m.1 + grow, ink, side);
                } else if k > 0.02 {
                    let at = if stub { (r + ri) / 2. } else { r * match l.pos {
                        Some(LabelPos::Center) => 0.5,
                        Some(LabelPos::InsideEnd) => 0.84,
                        _ => 0.68,
                    } };
                    let m = point(mid, at);
                    let ink = inks[nth].inside(i, c);
                    d.block(t, m.0, m.1, &ink, 0.5);
                }
            }
            begin += turn * angle;
        }
        // The border between rings.
        if stub && ri > hole {
            let c = (0..=48).map(|j| (cx + ri * (j as f32 * TAU / 48.).cos(), cy + ri * (j as f32 * TAU / 48.).sin())).collect();
            d.path(vec![(c, false)], 1., 0xFFFFFF, Dash::Solid);
        }
    }
}
/// Label of each slice.
fn texts(s: &Series) -> Vec<String> {
    if !s.labels.any() && s.point_labels.is_empty() {
        return vec![];
    }
    let p = pie_slices(s);
    let writer = Writer::new(s, None);
    (0..p.len()).map(|i| writer.text(s, i, s.values[i], Some(p[i]))).collect()
}
