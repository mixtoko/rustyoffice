use super::*;

fn runs(f: &mut Fonts, lines: &[&str], size: f32) -> Vec<Vec<Run>> {
    let face = f.find("Carlito", true, false);
    lines.iter().map(|t| vec![Run { shape: f.shape_text(&face, t), size, style: 0 }]).collect()
}
fn bounds(w: &Warped) -> (f32, f32, f32, f32) {
    w.letters.iter().flat_map(|l| &l.1).flat_map(|c| &c.0).fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)))
}

#[test]
fn every_preset_has_paths_in_its_box() {
    assert_eq!(definitions().unwrap().children.len(), 40);
    for n in PRESETS {
        let d = defaults(n);
        assert!(!d.is_empty(), "{n}");
        let p = guide_paths(n, &d, 300., 200.).unwrap();
        assert!(!p.is_empty() && p.iter().all(|c| c.len() >= 2), "{n}");
        for q in p.iter().flatten() {
            assert!((-1.0..=301.).contains(&q.0) && (-1.0..=201.).contains(&q.1), "{n}: {q:?}");
        }
        // Absurd boxes and values do not fail.
        for (w, h) in [(0., 0.), (1e7, 1.), (f32::NAN, 3.)] {
            guide_paths(n, &[("adj".into(), -9e18), ("adj1".into(), 9e18), ("adj2".into(), f64::NAN)], w, h);
        }
    }
    assert!(guide_paths("textNoShape", &[], 10., 10.).is_none());
    assert!(!is_warp("textNoShape") && is_warp("textWave1"));
    assert_eq!(defaults("textWave1"), [("adj1".to_string(), 12500.), ("adj2".to_string(), 0.)]);
    assert_eq!(defaults("textArchUp"), [("adj".to_string(), 10_800_000.)]);
}

#[test]
fn handles_go_back_to_their_values() {
    for n in PRESETS {
        let d = defaults(n);
        let hs = handles(n, &d, 300., 200.);
        assert!(!hs.is_empty(), "{n}");
        for (i, h) in hs.iter().enumerate() {
            let v = drag(n, &d, 300., 200., i, h.pos);
            let back = handles(n, &v.iter().cloned().chain(d.iter().cloned()).fold(vec![], |mut o: Vec<(String, f64)>, a| { if !o.iter().any(|x| x.0 == a.0) { o.push(a) } o }), 300., 200.);
            let p = back[i].pos;
            assert!((p.0 - h.pos.0).hypot(p.1 - h.pos.1) < 1.5, "{n} {i}: {p:?} {:?}", h.pos);
        }
    }
    // Moving the wave handle down makes it deeper.
    let d = defaults("textWave1");
    let v = drag("textWave1", &d, 300., 200., 0, (0., 30.));
    let a = v.iter().find(|a| a.0 == "adj1").unwrap().1;
    assert!((a - 15000.).abs() < 300., "{a}");
    // The arch follows the angle.
    let v = drag("textArchUp", &defaults("textArchUp"), 200., 200., 0, (100., 0.));
    assert!((v[0].1 - 16_200_000.).abs() < 100_000., "{v:?}");
}

#[test]
fn plain_text_fills_its_box() {
    let mut f = Fonts::default();
    let l = runs(&mut f, &["Hola"], 40.);
    let w = warp(&mut f, "textPlain", &defaults("textPlain"), 400., 100., &l, Options::default()).unwrap();
    assert_eq!(w.letters.len(), 4);
    let (x0, y0, x1, y1) = bounds(&w);
    assert!(x0 >= -1. && x0 < 30. && x1 > 370. && x1 <= 401., "{x0} {x1}");
    assert!(y0 >= -1. && y1 <= 101. && y1 - y0 > 60., "{y0} {y1}");
    // The same text again comes from the cache.
    let again = warp(&mut f, "textPlain", &defaults("textPlain"), 400., 100., &l, Options::default()).unwrap();
    assert!(Arc::ptr_eq(&w, &again));
    let other = warp(&mut f, "textPlain", &defaults("textPlain"), 401., 100., &l, Options::default()).unwrap();
    assert!(!Arc::ptr_eq(&w, &other));
    assert!(warp(&mut f, "textNoShape", &[], 10., 10., &l, Options::default()).is_none());
}

#[test]
fn arches_sit_on_their_path() {
    let mut f = Fonts::default();
    let l = runs(&mut f, &["Arco"], 20.);
    let up = warp(&mut f, "textArchUp", &defaults("textArchUp"), 200., 200., &l, Options::default()).unwrap();
    let (_, y0, _, y1) = bounds(&up);
    // On top of the arch, a little above the box.
    assert!(y0 < 0. && y1 < 20., "{y0} {y1}");
    let down = warp(&mut f, "textArchDown", &defaults("textArchDown"), 200., 200., &l, Options::default()).unwrap();
    let (x0, y0, x1, y1) = bounds(&down);
    assert!(y1 <= 201. && y0 > 160. && x0 > 40. && x1 < 160., "{x0} {y0} {x1} {y1}");
    // Two lines on a two-path preset share the box.
    let l = runs(&mut f, &["Uno", "Dos"], 20.);
    let w = warp(&mut f, "textWave1", &defaults("textWave1"), 200., 100., &l, Options::default()).unwrap();
    assert_eq!(w.letters.len(), 6);
    // Text too long for the circle is squeezed into it.
    let l = runs(&mut f, &["Un texto bastante largo para un círculo tan pequeño"], 20.);
    let w = warp(&mut f, "textCircle", &defaults("textCircle"), 60., 60., &l, Options::default()).unwrap();
    let (x0, y0, x1, y1) = bounds(&w);
    assert!(x0 > -40. && y0 > -40. && x1 < 100. && y1 < 100., "{x0} {y0} {x1} {y1}");
}

#[test]
fn huge_text_is_bounded() {
    let mut f = Fonts::default();
    let t = "W".repeat(10_000);
    let l = runs(&mut f, &[t.as_str(); 100], 50.);
    let w = warp(&mut f, "textWave2", &defaults("textWave2"), 500., 500., &l, Options { align: 0.5, same_heights: true, whole: None }).unwrap();
    assert!(w.letters.len() <= MAX_CHARS);
    assert!(w.letters.iter().flat_map(|l| &l.1).map(|c| c.0.len()).sum::<usize>() <= MAX_POINTS + MAX_CHARS * 64);
}

#[test]
fn every_gallery_style_draws_inside_its_box() {
    let mut f = Fonts::default();
    for s in GALLERY {
        assert!(is_warp(s.preset), "{}", s.preset);
        let o = sample(&mut f, &s, "Fontwork", [10., 20., 200., 100.]);
        assert!(o.len() >= 8, "{}", s.preset);
        for c in &o {
            let crate::Command::Figure(g) = c else { panic!() };
            for p in g.contours.iter().flat_map(|c| &c.0) {
                assert!(p.0 > -60. && p.0 < 270. && p.1 > -60. && p.1 < 180., "{} {p:?}", s.preset);
            }
        }
    }
}

#[test]
fn outlines_are_simplified_but_keep_their_shape() {
    // A square with many points on each side keeps only its corners.
    let mut v = vec![];
    for i in 0..40 {
        v.push((i as f32, 0.));
    }
    for i in 0..40 {
        v.push((40., i as f32));
    }
    for i in 0..40 {
        v.push((40. - i as f32, 40.));
    }
    for i in 0..40 {
        v.push((0., 40. - i as f32));
    }
    let s = super::simplify(v, 0.1);
    assert_eq!(s, [(0., 0.), (40., 0.), (40., 40.), (0., 40.)]);
    // A circle keeps enough points to stay round.
    let c: Vec<_> = (0..360).map(|i| ((i as f32).to_radians().cos() * 50., (i as f32).to_radians().sin() * 50.)).collect();
    let s = super::simplify(c, 0.1);
    assert!(s.len() > 20 && s.len() < 100, "{}", s.len());
    assert!(s.iter().all(|p| (p.0.hypot(p.1) - 50.).abs() < 0.01));
}

/// The middle of the first and the last letter, and how high the first one is.
fn over(name: &str, text: &[&str], size: f32, whole: Option<bool>) -> (Point, Point, f32) {
    let f = &mut Fonts::default();
    let l = runs(f, text, size);
    let w = warp(f, name, &defaults(name), 200., 200., &l, Options { whole, align: 0., ..Default::default() }).unwrap();
    let middle = |k: usize| {
        let (x0, y0, x1, y1) = bounds(&Warped { letters: vec![w.letters[k].clone()] });
        ((x0 + x1) / 2., (y0 + y1) / 2.)
    };
    // The longest side of its first stem, whichever way it looks.
    let v = &w.letters[0].1[0].0;
    let long = (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).fold(0., f32::max);
    (middle(0), middle(w.letters.len() - 1), long)
}
/// LibreOffice puts the middle of the letters on the arch, from its start.
#[test]
fn letters_ride_whole_over_an_arch() {
    let from_centre = |p: Point| (p.0 - 100.).hypot(p.1 - 100.);
    for (name, fits) in [("textArchUp", true), ("textArchUp", false), ("textCircle", true), ("textArchDown", true)] {
        let (a, b, _) = over(name, &["HHHHHHHHHHHH"], 12., Some(fits));
        assert!((from_centre(a) - 100.).abs() < 4. && (from_centre(b) - 100.).abs() < 4., "{name} {fits}: {a:?} {b:?}");
        assert!(a.0 < 6., "{name} {fits}: {a:?}");
        // As far as its end only if it is made to fit.
        assert_eq!(b.0 > 190. || name == "textCircle" && b.0 < 6., fits, "{name} {b:?}");
    }
    let (.., own) = over("textArchUp", &["HH"], 12., Some(false));
    let (.., big) = over("textArchUp", &["HH"], 12., Some(true));
    let (.., small) = over("textArchUp", &["HHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHHH"], 40., Some(false));
    assert!(own > 7.5 && own < 9. && big > own * 10. && small < 12., "{own} {big} {small}");
    // Of two lines, an em apart, the middle of the first one; made to fit, that of both.
    let (a, b, _) = over("textArchUp", &["H", "H"], 20., Some(false));
    assert!((from_centre(a) - 100.).abs() < 2. && (from_centre(b) - 80.).abs() < 2., "{a:?} {b:?}");
    let (a, b, _) = over("textArchUp", &["HHHHHHHHHHHH", "HHHHHHHHHHHH"], 20., Some(true));
    assert!(((from_centre(a) + from_centre(b)) / 2. - 100.).abs() < 2. && from_centre(a) - from_centre(b) > 30., "{a:?} {b:?}");
}
/// Between two paths, all the lines have the same scale, and what is seen of them all goes from one to the other.
#[test]
fn lines_of_libreoffice_have_the_same_scale() {
    let f = &mut Fonts::default();
    let mut of = |text: &[&str], whole, align| {
        let l = runs(f, text, 20.);
        let w = warp(f, "textPlain", &defaults("textPlain"), 200., 100., &l, Options { whole, align, ..Default::default() }).unwrap();
        w.letters.iter().map(|l| bounds(&Warped { letters: vec![l.clone()] })).collect::<Vec<_>>()
    };
    let near = |a: f32, b: f32| (a - b).abs() < 1.;
    let wide = |b: (f32, f32, f32, f32)| b.2 - b.0;
    // The second line is as long as the first one here, and in OOXML.
    let v = of(&["HHHH", "H"], None, 0.);
    assert!(wide(v[4]) > 3. * wide(v[0]));
    let v = of(&["HHHH", "H"], Some(true), 0.);
    assert!(near(wide(v[4]), wide(v[0])) && near(v[0].0, 0.) && near(v[3].2, 200.) && near(v[4].0, 0.) && near(v[0].1, 0.) && near(v[4].3, 100.), "{v:?}");
    let (middle, right) = (of(&["HHHH", "H"], Some(true), 0.5), of(&["HHHH", "H"], Some(true), 1.));
    assert!(((middle[4].0 + middle[4].2) / 2. - 100.).abs() < 5. && right[4].2 > 190., "{middle:?} {right:?}");
    // As wide as they are, half a line lower for each one more.
    let own = of(&["HHHH", "H"], Some(false), 0.);
    assert!(near(own[0].0, 0.) && own[3].2 > 50. && own[3].2 < 60. && near(own[0].1, own[4].3 - 100.) && own[0].1 > 25., "{own:?}");
    // An empty one takes its place.
    let empty = of(&["H", "", "H"], Some(true), 0.);
    assert!(empty[1].1 - empty[0].3 > 40., "{empty:?}");
}
