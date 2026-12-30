//! A group that is turned or flipped: a drawing has no such thing, so its shapes carry it.
use super::model::*;

/// Turns and flips the shapes of a group, already in slide measurements, as its box says.
pub(super) fn turn(v: &mut [Shape], g: &Rect) {
    if !g.fh && !g.fv && g.rot == 0. {
        return;
    }
    let center = (g.x as f64 + g.w as f64 / 2., g.y as f64 + g.h as f64 / 2.);
    each(v, center, g);
}
/// Whether there is one like that among these shapes, however deep.
pub(super) fn any(v: &[Shape], like: &dyn Fn(&Shape) -> bool) -> bool {
    v.iter().any(|f| like(f) || matches!(&f.kind, Kind::Group(v) if any(v, like)))
}
fn each(v: &mut [Shape], center: (f64, f64), g: &Rect) {
    for f in v {
        if let Kind::Group(v) = &mut f.kind {
            each(v, center, g);
            f.bbox = super::read_odp::box_of(v);
            continue;
        }
        let b = &mut f.bbox;
        let (w, h) = (b.w as f64, b.h as f64);
        let (mut x, mut y) = (b.x as f64 + w / 2. - center.0, b.y as f64 + h / 2. - center.1);
        if g.fh {
            (x, b.fh, b.rot) = (-x, !b.fh, -b.rot);
        }
        if g.fv {
            (y, b.fv, b.rot) = (-y, !b.fv, -b.rot);
        }
        // Glue points are where they are seen in the box.
        for p in &mut f.glue {
            if g.fh {
                p.1 = 1. - p.1;
            }
            if g.fv {
                p.2 = 1. - p.2;
            }
        }
        let (s, c) = g.rot.to_radians().sin_cos();
        b.rot = (b.rot + g.rot).rem_euclid(360.);
        b.x = (center.0 + x * c - y * s - w / 2.).round() as Emu;
        b.y = (center.1 + x * s + y * c - h / 2.).round() as Emu;
    }
}

/// OOXML flips a shape and then turns it. LibreOffice mirrors the shape already turned, so with
/// one flip the turn goes the other way.
pub(crate) fn mirrored_turn(rot: f64, mirrored: bool) -> f64 {
    if mirrored && rot != 0. {
        (-rot).rem_euclid(360.)
    } else {
        rot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_carry_the_turn_of_their_group() {
        let one = |x, y| Shape { bbox: Rect { x, y, w: 20, h: 10, rot: 30., ..Default::default() }, glue: vec![(4, 0.25, 0.5)], ..Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] }) };
        let inner = Shape::fresh(Kind::Group(vec![one(180, 90)]));
        let mut v = vec![one(100, 100), inner];
        // Flipped side to side and turned a quarter, about (150, 100).
        turn(&mut v, &Rect { x: 100, y: 50, w: 100, h: 100, rot: 90., fh: true, fv: false });
        let a = v[0].bbox;
        assert_eq!((a.x, a.y, a.rot, a.fh, a.fv), (135, 135, 60., true, false));
        assert_eq!(v[0].glue[0].1, 0.75);
        let Kind::Group(w) = &v[1].kind else { panic!() };
        assert_eq!((w[0].bbox.x, w[0].bbox.y), (145, 55));
        assert_eq!((v[1].bbox.x, v[1].bbox.y), (145, 55));
    }

    #[test]
    fn a_flipped_shape_turns_as_in_libreoffice() {
        let b = [100., 100., 200., 100.];
        let mut e = presentation::edit::Editor::blank();
        let id = e.insert_shape(0, 0, b).unwrap();
        e.rotate_shapes(0, &[(id, b, 30.)]).unwrap();
        // ODF counts against the clock.
        for flip in [false, true] {
            if flip {
                e.flip_shapes(0, &[id], true).unwrap();
                e.rotate_shapes(0, &[(id, b, 30.)]).unwrap();
            }
            let pptx = e.bytes().unwrap();
            let mirrored = super::super::tests::pptx_model(&pptx).slides[0].shapes.last().unwrap().bbox.fh;
            let odp = crate::slides::from_pptx(&pptx).unwrap().bytes;
            let written = std::cell::Cell::new(0.);
            super::super::tests::relayout(&odp, &|n, s| {
                if n == "content.xml" {
                    let at = s.find("rotate (").unwrap() + 8;
                    written.set(s[at..].split(')').next().unwrap().parse::<f64>().unwrap().to_degrees().rem_euclid(360.));
                }
                s
            });
            let turn: f64 = if mirrored { 30. } else { -30. };
            assert!((written.get() - turn.rem_euclid(360.)).abs() < 0.01, "{} {turn}", written.get());
            let back = super::super::tests::pptx_model(&crate::slides::to_pptx(&odp).unwrap().bytes);
            let a = back.slides[0].shapes.last().unwrap().bbox;
            assert!((a.rot - 30.).abs() < 0.01 && a.fh == mirrored, "{} {}", a.rot, a.fh);
        }
    }

    /// A frame has no sides to change: a text upside down came back the right way up.
    #[test]
    fn a_text_upside_down_stays_so() {
        let mut e = presentation::edit::Editor::blank();
        e.insert_text_box(0, [100., 100., 200., 100.]).unwrap();
        let mut f = render::Fonts::default();
        // The title of the slide too, which is always a frame.
        let v = e.draw(0, &mut f).unwrap().1;
        for s in [&v[0], v.last().unwrap()] {
            let zero = presentation::edit::BodyPos { p: 0, i: 0 };
            e.write(0, s.id, s.text.as_ref().unwrap().body, zero, zero, "abajo", &[]).unwrap();
            e.set_boxes(0, &[(s.id, s.bbox)]).unwrap();
            e.flip_shapes(0, &[s.id], false).unwrap();
        }
        let back = crate::slides::to_pptx(&crate::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
        let texts: Vec<_> = super::super::tests::pptx_model(&back).slides.remove(0).shapes.into_iter().filter(|f| f.text.as_ref().is_some_and(|t| t.paragraphs.iter().any(|p| !p.runs.is_empty()))).map(|f| f.bbox).collect();
        assert_eq!(texts.len(), 2);
        for b in texts {
            assert!(b.fv != ((b.rot - 180.).abs() < 0.01), "{b:?}");
        }
    }
}
