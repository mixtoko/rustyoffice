//! Treemaps: rectangles as big as their values, together by branches.
use super::*;
use ooxml::chart::modern::{tree, Branch};

pub(super) fn draw(d: &mut D, g: &Chart, a: Area) {
    let Some(s) = g.groups.first().and_then(|q| q.series.first()) else { return };
    let all = tree(s);
    let from = d.o.len();
    for ((i, b), r) in all.iter().enumerate().zip(squares(&all, [a.x, a.y, a.w, a.h])) {
        let c = b.own_color(s).unwrap_or_else(|| g.palette(i));
        branch(d, g, s, b, r, c, true);
    }
    d.tag(from, Part::Series(0));
}
fn branch(d: &mut D, g: &Chart, s: &Series, b: &Branch, [x, y, w, h]: [f32; 4], c: Color, first: bool) {
    let ink = Ink { color: contrast(c), ..d.ink(&s.labels.font, &g.font, 1., false) };
    let t = ink.t;
    if b.inside.is_empty() {
        let c = b.point.and_then(|p| s.point_color(p)).unwrap_or(c);
        d.o.push(Command::Rect { x, y, w: (w - 1.).max(0.3), h: (h - 1.).max(0.3), color: c });
        let l = b.point.and_then(|p| s.point_labels.iter().find(|x| x.0 == p)).map_or(Some(&s.labels), |x| x.1.as_ref());
        let Some(l) = l.filter(|l| l.any() && h > t * 1.4 && w > t * 1.6) else { return };
        let value = l.value.then(|| Format::parse(l.format.as_deref().unwrap_or("General")).number(b.size, false).text.to_string());
        let text = [l.category.then(|| b.name.clone()), value].into_iter().flatten().collect::<Vec<_>>().join(l.separator.as_deref().unwrap_or(", "));
        let text = d.crop(&text, &ink, w - t * 0.8);
        d.text(&text, x + t * 0.4, y + t * 1.2, &ink, 0.);
        return;
    }
    // The name of the first ones, over all theirs.
    let strip = if first && h > t * 3. && w > t * 3. { t * 1.5 } else { 0. };
    if strip > 0. {
        d.o.push(Command::Rect { x, y, w: (w - 1.).max(0.3), h: strip, color: c });
        let ink = Ink { color: contrast(c), ..d.ink(&s.labels.font, &g.font, 1., true) };
        let text = d.crop(&b.name, &ink, w - t * 0.8);
        d.text(&text, x + t * 0.4, y + t * 1.1, &ink, 0.);
    }
    for (b, r) in b.inside.iter().zip(squares(&b.inside, [x, y + strip, w, h - strip])) {
        branch(d, g, s, b, r, c, false);
    }
}

/// Where each one goes, as square as they can be. They come from the greatest to the least.
fn squares(v: &[Branch], [mut x, mut y, mut w, mut h]: [f32; 4]) -> Vec<[f32; 4]> {
    let mut left: f64 = v.iter().map(|b| b.size).sum();
    let mut out = Vec::with_capacity(v.len());
    let mut i = 0;
    while i < v.len() {
        if left <= 0. || !left.is_finite() {
            out.push([x, y, 0., 0.]);
            i += 1;
            continue;
        }
        let k = (w * h) as f64 / left;
        let side = w.min(h).max(0.01) as f64;
        // As many in this row as make it squarer.
        let worst = |sum: f64, most: f64, least: f64| {
            let row = sum * k;
            (side * side * most * k / (row * row)).max(row * row / (side * side * (least * k).max(1e-9)))
        };
        let (mut n, mut sum) = (1, v[i].size);
        while let Some(b) = v.get(i + n) {
            if worst(sum + b.size, v[i].size, b.size) > worst(sum, v[i].size, v[i + n - 1].size) {
                break;
            }
            sum += b.size;
            n += 1;
        }
        let deep = ((sum * k / side) as f32).min(w.max(h));
        let mut at = 0.;
        for b in &v[i..i + n] {
            let long = (b.size / sum.max(f64::MIN_POSITIVE) * side) as f32;
            out.push(if w >= h { [x, y + at, deep, long] } else { [x + at, y, long, deep] });
            at += long;
        }
        if w >= h {
            (x, w) = (x + deep, (w - deep).max(0.));
        } else {
            (y, h) = (y + deep, (h - deep).max(0.));
        }
        left -= sum;
        i += n;
    }
    out
}
