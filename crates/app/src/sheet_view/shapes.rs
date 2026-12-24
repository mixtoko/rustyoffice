//! Shapes over the sheet, with their outline and their text.
use super::*;
use render::geometry::{self, GeomPath};
use render::{Figure, Paint};
use spreadsheet::shapes::{Outline, Place, Shape, Warp};

const PT: f32 = 96. / 72.;

pub fn outline(s: &Shape, w: f32, h: f32) -> Vec<GeomPath> {
    match &s.outline {
        Outline::Custom(n) => geometry::custom(n, w, h),
        Outline::Preset(n, v) => {
            let adjust = |k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1);
            geometry::preset(n, &adjust, w, h).or_else(|| geometry::preset("rect", &|_| None, w, h)).unwrap_or_default()
        }
    }
}
/// The head of an arrow whose tip is `b`, coming from `a`.
fn head(a: (f32, f32), b: (f32, f32), size: f32) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy).max(0.01);
    let (ux, uy) = (dx / n * size, dy / n * size);
    vec![b, (b.0 - ux - uy * 0.5, b.1 - uy + ux * 0.5), (b.0 - ux + uy * 0.5, b.1 - uy - ux * 0.5)]
}

/// The text of a shape bent along its path.
fn bent(s: &Shape, k: &Warp, [x, y, w, h]: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    use render::fontwork::{warp, Contours, Options, Run, MAX_CHARS, MAX_LINES};
    let (turn, lying) = s.letters();
    let (bw, bh) = if lying { (h, w) } else { (w, h) };
    let face = f.find(k.font.as_deref().unwrap_or("Carlito"), s.bold, s.italic);
    let lines: Vec<Vec<Run>> = s.text.split('\n').take(MAX_LINES).map(|t| t.char_indices().nth(MAX_CHARS).map_or(t, |x| &t[..x.0])).map(|t| vec![Run { shape: f.shape_text(&face, t), size: s.size * PT * z, style: 0 }]).collect();
    let align = [0., 0.5, 1.][s.across as usize];
    let Some(r) = warp(f, &k.preset, &k.adjust, bw, bh, &lines, Options { align, ..Default::default() }) else { return };
    let (sin, cos) = turn.to_radians().sin_cos();
    let at = |c: &Contours, (mx, my): (f32, f32)| -> Vec<(Vec<(f32, f32)>, bool)> {
        let place = |p: &(f32, f32)| {
            let (dx, dy) = (p.0 - bw / 2., p.1 - bh / 2.);
            (x + w / 2. + dx * cos - dy * sin + mx, y + h / 2. + dx * sin + dy * cos + my)
        };
        c.iter().map(|(v, closed)| (v.iter().map(place).collect(), *closed)).collect()
    };
    if let Some(q) = k.shadow {
        o.extend(r.letters.iter().map(|l| Command::Figure(Figure { contours: at(&l.1, (q.offset.0 * z, q.offset.1 * z)), fill: Some(Paint::Solid(q.color, q.alpha)), stroke: None }.into())));
    }
    let fill = k.fill.map(|(a, b)| {
        if a == b {
            return Paint::Solid(a, 1.);
        }
        let end = |d: f32| (x + w / 2. - d * sin, y + h / 2. + d * cos);
        Paint::Linear { a: end(-bh / 2.), b: end(bh / 2.), stops: vec![(0., a, 1.), (1., b, 1.)] }
    });
    let stroke = k.outline.map(|(color, t)| render::Stroke { thickness: (t * z).max(0.5), color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
    if fill.is_some() || stroke.is_some() {
        o.extend(r.letters.iter().map(|l| Command::Figure(Figure { contours: at(&l.1, (0., 0.)), fill: fill.clone(), stroke }.into())));
    }
}

pub fn draw(s: &Shape, whole: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    let [x, y, w, h] = whole;
    let (cx, cy) = (w / 2., h / 2.);
    let (sin, cos) = s.rotation.to_radians().sin_cos();
    let place = |(mut px, mut py): (f32, f32)| {
        if s.flip.0 {
            px = w - px;
        }
        if s.flip.1 {
            py = h - py;
        }
        let (dx, dy) = (px - cx, py - cy);
        (x + cx + dx * cos - dy * sin, y + cy + dx * sin + dy * cos)
    };
    let thickness = (s.width * z).max(0.5);
    for p in outline(s, w, h) {
        let shade = GeomPath { contours: vec![], curves: vec![], ..p };
        let contours: Vec<(Vec<(f32, f32)>, bool)> = p.contours.into_iter().map(|(v, closed)| (v.into_iter().map(place).collect(), closed)).collect();
        if let Some(c) = s.border.filter(|_| s.line) {
            if let Some((v, _)) = contours.first().filter(|c| c.0.len() > 1) {
                let size = (thickness * 4.).max(7. * z);
                let n = v.len();
                for (_, a, b) in [(s.heads.0, v[1], v[0]), (s.heads.1, v[n - 2], v[n - 1])].into_iter().filter(|h| h.0) {
                    o.push(Command::Polygon { points: head(a, b, size), color: c });
                }
            }
        }
        o.push(Command::Figure(
            Figure {
                contours,
                fill: s.fill.filter(|_| p.fill && !s.line).map(|c| Paint::Solid(shade.tint(c), 1.)),
                stroke: s.border.filter(|_| p.line).map(|color| render::Stroke { thickness, color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: s.join }),
            }
            .into(),
        ));
    }
    if s.text.is_empty() || s.line {
        return;
    }
    if let Some(w) = s.warp.as_ref().filter(|w| render::fontwork::is_warp(&w.preset)) {
        return bent(s, w, whole, z, f, o);
    }
    let face = f.find("Carlito", s.bold, s.italic);
    let t = [Run { text: s.text.clone(), face, size: s.size * PT * z, color: s.color, underline: false, strike: false, rise: 0. }];
    // Lying down, the letters have the height of the shape for their lines.
    let (turn, lying) = s.letters();
    let (x, y, w, h) = if lying { (x + (w - h) / 2., y + (h - w) / 2., h, w) } else { (x, y, w, h) };
    let margin = (9.6 * z).min(w / 8.);
    let lines = compose(&t, Some((w - 2. * margin).max(1.)), h.max(1.) * 2., f);
    let height: f32 = lines.iter().map(|l| l.height()).sum();
    let mut yy = match s.down {
        Place::Start => y + 4.8 * z,
        Place::Middle => y + (h - height) / 2.,
        Place::End => y + h - height - 4.8 * z,
    }
    .max(y);
    let (sin, cos) = turn.to_radians().sin_cos();
    // The clip cannot be turned: it is the box around.
    let (bw, bh) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
    o.push(Command::Clip { x: x + (w - bw) / 2., y: y + (h - bh) / 2., w: bw, h: bh });
    let begin = o.len();
    for l in lines {
        let free = w - 2. * margin - l.width;
        let dx = match s.across {
            Place::Start => 0.,
            Place::Middle => free / 2.,
            Place::End => free,
        };
        l.paint(&t, x + margin + dx.max(0.), yy + l.asc, o);
        yy += l.height();
    }
    if turn != 0. {
        for q in &mut o[begin..] {
            if let Command::Text { x: tx, y: ty, rotation, .. } = q {
                let (dx, dy) = (*tx - x - w / 2., *ty - y - h / 2.);
                (*tx, *ty) = (x + w / 2. + dx * cos - dy * sin, y + h / 2. + dx * sin + dy * cos);
                *rotation = (*rotation - turn).rem_euclid(360.);
            }
        }
    }
    o.push(Command::EndClip);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bent_letters_fill_their_shape() {
        let mut f = Fonts::default();
        let mut b = |rotation: f32| {
            let s = Shape { text: "Fontwork".into(), fill: None, border: None, rotation, warp: Some(Warp::new("textPlain")), ..Shape::new("rect") };
            let mut o = vec![];
            draw(&s, [100., 100., 200., 40.], 1., &mut f, &mut o);
            assert!(!o.iter().any(|q| matches!(q, Command::Text { .. })));
            let (mut a, mut z) = ((f32::MAX, f32::MAX), (0f32, 0f32));
            for q in &o {
                if let Command::Figure(g) = q {
                    for p in g.contours.iter().flat_map(|c| &c.0).filter(|_| g.fill.is_some()) {
                        (a, z) = ((a.0.min(p.0), a.1.min(p.1)), (z.0.max(p.0), z.1.max(p.1)));
                    }
                }
            }
            [a.0, a.1, z.0, z.1].map(|v| v.round() as i32)
        };
        let near = |a: [i32; 4], b: [i32; 4]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 4);
        let (level, up) = (b(0.), b(90.));
        assert!(near(level, [100, 100, 300, 140]), "{level:?}");
        assert!(near(up, [180, 20, 220, 220]), "{up:?}");
    }
    #[test]
    fn letters_turn_with_their_shape() {
        let mut f = Fonts::default();
        let mut text = |s: &Shape| {
            let mut o = vec![];
            draw(s, [100., 100., 200., 40.], 1., &mut f, &mut o);
            o.iter().find_map(|q| if let Command::Text { x, y, rotation, .. } = q { Some((*x, *y, *rotation)) } else { None }).unwrap()
        };
        let mut s = Shape { text: "Turned".into(), ..Shape::new("rect") };
        let (x, y, r) = text(&s);
        assert!(r == 0. && x > 100. && y > 100. && y < 140.);
        // Upside down they start at the other side of the middle.
        s.rotation = 180.;
        let u = text(&s);
        assert!((u.0 + x - 400.).abs() < 0.1 && (u.1 + y - 240.).abs() < 0.1 && u.2 == 180., "{u:?}");
        // To the right, they go down.
        s.rotation = 90.;
        let t = text(&s);
        assert!(t.2 == 270. && (t.1 - 120. - (x - 200.)).abs() < 0.1, "{t:?}");
        s.upright = true;
        assert_eq!(text(&s).2, 0.);
        (s.rotation, s.upright, s.turn) = (0., false, 270.);
        assert_eq!(text(&s).2, 90.);
    }
}
