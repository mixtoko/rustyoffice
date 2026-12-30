//! RustyDraw from the user's side: tools, gestures, menus, zoom and export.
use super::stroke::{ends, shape_pos, DrawCmd, GRID};
use super::*;
use crate::ui::tests::Bench;

fn drawing() -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    b
}
fn vd(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().expect("no es un dibujo")
}
/// From page points to the screen.
fn pant(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    let s = vd(b).position;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn drag(b: &mut Bench, a: (f32, f32), z: (f32, f32), steps: usize) {
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, Mods::default(), 1);
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn tool(b: &mut Bench, k: u8) {
    b.app.make(Action::Impress(Op::Drawing(OpD::Herr(k))));
}
/// Draws with tool `k` from one page point to another; the new shape.
fn draw_stroke(b: &mut Bench, k: u8, a: (f32, f32), z: (f32, f32)) -> u32 {
    tool(b, k);
    let (a, z) = (pant(b, a), pant(b, z));
    drag(b, a, z, 6);
    assert_eq!(vd(b).sel.len(), 1, "lo nuevo queda elegido");
    vd(b).sel[0]
}
fn shape(b: &mut Bench, id: u32) -> ShapeView {
    // The shapes as drawn are known after painting.
    b.paint();
    vd(b).shape(id).expect("forma").clone()
}
fn how_many(b: &mut Bench) -> usize {
    b.paint();
    vd(b).shapes().len()
}
fn center(f: &ShapeView) -> (f32, f32) {
    (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.)
}
fn near(a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
}
fn slide(b: &mut Bench) -> String {
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap()
}

#[test]
fn new_drawing_without_notes_or_placeholders() {
    let mut b = drawing();
    assert_eq!(b.app.tabs[0].title, "Dibujo 1");
    assert!(vd(&mut b).is_drawing() && vd(&mut b).without_notes);
    assert!(vd(&mut b).shapes().is_empty());
    let (w, h) = vd(&mut b).sizes();
    assert!(w > h && (w - 841.9).abs() < 0.5, "A4 apaisado: {w}x{h}");
    // The drawing toolbar, not the slides one.
    assert!(b.app.areas.iter().any(|z| z.1 == Action::Impress(Op::Drawing(OpD::Herr(1)))));
    assert!(!b.app.areas.iter().any(|z| z.1 == Action::Present));
    b.app.new_drawing();
    assert_eq!(b.app.tabs[1].title, "Dibujo 2");
}

#[test]
fn shapes_following_connector_and_undo() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (250., 200.));
    assert!(vd(&mut b).tool().is_none(), "la herramienta vale para una forma");
    let e = draw_stroke(&mut b, 6, (500., 100.), (650., 220.));
    let c = draw_stroke(&mut b, 3, (200., 150.), (580., 160.));
    let s = slide(&mut b);
    assert!(s.contains("prst=\"rect\"") && s.contains("prst=\"ellipse\""));
    assert!(s.contains("stCxn") && s.contains("endCxn"), "{s}");
    // Glued to the nearest sites: the rectangle's right side and the ellipse's left side.
    let (fr, fe, fc) = (shape(&mut b, r), shape(&mut b, e), shape(&mut b, c));
    let [a, z] = ends(&fc);
    assert!(near(a, shape_pos(&fr, 3), 0.5) && near(z, shape_pos(&fe, 1), 0.5), "{a:?} {z:?}");
    // Moving the rectangle down drags the connector's start with it.
    let (from, until) = (pant(&mut b, center(&fr)), pant(&mut b, (center(&fr).0, center(&fr).1 + 200.)));
    drag(&mut b, from, until, 4);
    let (fr, fc) = (shape(&mut b, r), shape(&mut b, c));
    assert!((fr.bbox[1] - 300.).abs() < 1.5, "{:?}", fr.bbox);
    let [a, _] = ends(&fc);
    assert!(near(a, shape_pos(&fr, 3), 0.5) || near(a, shape_pos(&fr, 0), 0.5), "{a:?}");
    // Undo puts it all back in one step.
    b.key(Key::Char('z'), true);
    let (fr, fc) = (shape(&mut b, r), shape(&mut b, c));
    assert!((fr.bbox[1] - 100.).abs() < 1.5);
    assert!(near(ends(&fc)[0], shape_pos(&fr, 3), 0.5));
    // Deleting a glued shape leaves a free line.
    vd(&mut b).sel = vec![e];
    b.key(Key::Delete, false);
    assert!(!slide(&mut b).contains("endCxn"));
    assert_eq!(how_many(&mut b), 2);
}

#[test]
fn arrows_lines_and_their_endpoints() {
    let mut b = drawing();
    let f = draw_stroke(&mut b, 2, (300., 300.), (100., 100.));
    let s = slide(&mut b);
    assert!(s.contains("<a:tailEnd type=\"triangle\""), "{s}");
    let fv = shape(&mut b, f);
    assert!(fv.line);
    let [a, z] = ends(&fv);
    assert!(near(a, (300., 300.), 0.6) && near(z, (100., 100.), 0.6), "{a:?} {z:?}");
    // Clicking near the middle of the line takes it; far from it inside its box does not.
    let p = pant(&mut b, (200., 200.));
    b.click(p.0, p.1);
    assert_eq!(vd(&mut b).sel, vec![f]);
    let p = pant(&mut b, (280., 120.));
    b.click(p.0, p.1);
    assert!(vd(&mut b).sel.is_empty());
    // Its end is dragged on its own.
    vd(&mut b).sel = vec![f];
    b.paint();
    let (de, a_) = (pant(&mut b, (100., 100.)), pant(&mut b, (100., 400.)));
    drag(&mut b, de, a_, 4);
    let [a, z] = ends(&shape(&mut b, f));
    assert!(near(a, (300., 300.), 0.6) && near(z, (100., 400.), 0.6), "{a:?} {z:?}");
    // Width, dash and heads from the menus.
    b.app.drawing_op(OpD::Width(4));
    b.app.drawing_op(OpD::DashStyle(2));
    b.app.drawing_op(OpD::Arrowheads(3));
    let s = slide(&mut b);
    assert!(s.contains("w=\"38100\"") && s.contains("prstDash val=\"dash\"") && s.contains("<a:headEnd type=\"triangle\""), "{s}");
    // A plain line has no heads.
    draw_stroke(&mut b, 1, (400., 100.), (600., 100.));
    assert!(slide(&mut b).contains("prst=\"line\""));
}

#[test]
fn freehand_text_and_basic_shapes() {
    let mut b = drawing();
    tool(&mut b, 4);
    let points: Vec<(f32, f32)> = (0..=40).map(|i| i as f32 / 40. * std::f32::consts::TAU).map(|t| (300. + 80. * t.cos(), 300. + 80. * t.sin())).collect();
    let p0 = pant(&mut b, points[0]);
    b.app.move_to(p0.0, p0.1);
    b.app.press(p0.0, p0.1, Mods::default(), 1);
    for p in &points[1..] {
        let q = pant(&mut b, *p);
        b.app.move_to(q.0, q.1);
    }
    let q = pant(&mut b, points[40]);
    b.app.release(q.0, q.1);
    b.paint();
    let s = slide(&mut b);
    assert!(s.contains("<a:custGeom>") && s.contains("<a:close/>"), "un trazo que vuelve a su principio se cierra");
    // Shapes menu: a star.
    b.app.drawing_op(OpD::Tool(DrawCmd::Shape(5, 1)));
    let p = pant(&mut b, (500., 100.));
    let q = pant(&mut b, (600., 200.));
    drag(&mut b, p, q, 3);
    assert!(slide(&mut b).contains("prst=\"star5\""));
    // Text box: writing right away.
    let t = draw_stroke(&mut b, 8, (100., 450.), (400., 500.));
    assert!(vd(&mut b).text.as_ref().is_some_and(|x| x.shape == t));
    for c in "Hola".chars() {
        b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
    b.key(Key::Esc, false);
    assert!(slide(&mut b).contains(">Hola<"));
}

#[test]
fn rotate_flip_and_grid() {
    let mut b = drawing();
    b.app.drawing_op(OpD::Grid);
    assert!(vd(&mut b).grid());
    // With the grid, what is drawn starts and ends on it.
    let r = draw_stroke(&mut b, 5, (101., 99.), (203., 152.));
    let c = shape(&mut b, r).bbox;
    for v in c {
        assert!((v / GRID - (v / GRID).round()).abs() < 0.01, "{c:?}");
    }
    // The rotation handle above the shape, turned a quarter to the right: 90 degrees (on the
    // grid, in steps of 15).
    let f = shape(&mut b, r);
    let (cx, cy) = center(&f);
    let handle = pant(&mut b, (cx, f.bbox[1]));
    let handle = (handle.0, handle.1 - 22.);
    let d = pant(&mut b, (cx + 300., cy + 3.));
    drag(&mut b, handle, d, 6);
    assert!((shape(&mut b, r).rotation - 90.).abs() < 0.01, "{}", shape(&mut b, r).rotation);
    b.app.make(Action::Impress(Op::Rotate(90)));
    assert!((shape(&mut b, r).rotation - 180.).abs() < 0.01);
    b.app.drawing_op(OpD::Flip(true));
    assert!(slide(&mut b).contains("flipH=\"1\""));
    // Moving snaps the corner to the grid.
    let (p, q) = (pant(&mut b, (cx, cy)), pant(&mut b, (cx + 33., cy + 17.)));
    drag(&mut b, p, q, 3);
    let c = shape(&mut b, r).bbox;
    assert!((c[0] / GRID - (c[0] / GRID).round()).abs() < 0.01, "{c:?}");
}

#[test]
fn group_align_and_distribute() {
    let mut b = drawing();
    let ids = [draw_stroke(&mut b, 5, (50., 50.), (100., 100.)), draw_stroke(&mut b, 6, (200., 120.), (300., 160.)), draw_stroke(&mut b, 5, (500., 80.), (520., 200.))];
    vd(&mut b).sel = ids.to_vec();
    b.app.drawing_op(OpD::Align(3));
    assert!(ids.iter().all(|id| (shape(&mut b, *id).bbox[1] - 50.).abs() < 0.5), "arriba");
    b.app.drawing_op(OpD::Distribute(true));
    let c: Vec<[f32; 4]> = ids.iter().map(|id| shape(&mut b, *id).bbox).collect();
    let (h1, h2) = (c[1][0] - (c[0][0] + c[0][2]), c[2][0] - (c[1][0] + c[1][2]));
    assert!((h1 - h2).abs() < 0.5 && (c[0][0] - 50.).abs() < 0.5 && (c[2][0] - 500.).abs() < 0.5, "{c:?}");
    // With the page, there is as much at its sides as between them.
    vd(&mut b).extra.to_page = true;
    b.app.drawing_op(OpD::Distribute(true));
    let wide = vd(&mut b).sizes().0;
    let c: Vec<[f32; 4]> = ids.iter().map(|id| shape(&mut b, *id).bbox).collect();
    let (h1, h2) = (c[1][0] - (c[0][0] + c[0][2]), wide - c[2][0] - c[2][2]);
    assert!((h1 - c[0][0]).abs() < 0.5 && (h1 - h2).abs() < 0.5, "{c:?}");
    b.app.drawing_op(OpD::Align(3));
    assert!(ids.iter().all(|id| shape(&mut b, *id).bbox[1].abs() < 0.5));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    vd(&mut b).extra.to_page = false;
    vd(&mut b).sel = ids.to_vec();
    b.app.make(Action::Impress(Op::Group));
    assert_eq!(how_many(&mut b), 1);
    let g = vd(&mut b).sel[0];
    assert!(slide(&mut b).contains("<p:grpSp>"));
    // The group moves as one.
    let f = shape(&mut b, g);
    let (p, q) = (pant(&mut b, (60., 60.)), pant(&mut b, (60., 260.)));
    drag(&mut b, p, q, 3);
    assert!((shape(&mut b, g).bbox[1] - f.bbox[1] - 200.).abs() < 1.);
    b.app.make(Action::Impress(Op::Ungroup));
    assert_eq!(how_many(&mut b), 3);
    assert_eq!(vd(&mut b).sel.len(), 3);
    b.paint();
    assert!(vd(&mut b).shapes().iter().all(|f| (f.bbox[1] - 250.).abs() < 1.), "las piezas quedan donde estaba el grupo");
    for _ in 0..3 {
        b.key(Key::Char('z'), true);
    }
    assert_eq!(how_many(&mut b), 3);
    assert!(ids.iter().all(|id| (shape(&mut b, *id).bbox[1] - 50.).abs() < 0.5), "deshecho hasta la alineación");
}

#[test]
fn zoom_wheel_and_pages() {
    let mut b = drawing();
    let k0 = vd(&mut b).position.k;
    let s = vd(&mut b).position.canvas;
    // The same zoom as RustyImpress, keeping the point under the mouse where it is.
    // (Near an edge the scroll stops at the margin, so not every point can stay.)
    let m = (s[0] + s[2] * 0.5, s[1] + s[3] * 0.4);
    let low = |b: &mut Bench| {
        let s = vd(b).position;
        ((m.0 - s.ox) / s.k, (m.1 - s.oy) / s.k)
    };
    let p0 = low(&mut b);
    b.app.move_to(m.0, m.1);
    let ctrl = Mods { ctrl: true, ..Default::default() };
    for _ in 0..3 {
        b.app.wheel(0., -60., ctrl);
    }
    b.paint();
    let k1 = vd(&mut b).position.k;
    assert!((k1 / k0 - 1.5).abs() < 1e-3 && (vd(&mut b).zoom() - 1.5).abs() < 1e-4, "{k0} → {k1}");
    let p1 = low(&mut b);
    assert!((p1.0 - p0.0).abs() < 2. && (p1.1 - p0.1).abs() < 2., "{p0:?} {p1:?}");
    // The wheel scrolls a zoomed drawing instead of changing page.
    let oy = vd(&mut b).position.oy;
    b.app.wheel(0., 40., Mods::default());
    b.paint();
    assert!(vd(&mut b).position.oy < oy);
    b.app.make(Action::Zoom(0));
    b.paint();
    assert!((vd(&mut b).position.k - k0).abs() < 1e-4, "ver la página entera");
    // Pages: new, then the thumbnails reorder them.
    b.app.drawing_op(OpD::NewPage);
    assert_eq!((vd(&mut b).num(), vd(&mut b).current), (2, 1));
    assert!(vd(&mut b).shapes().is_empty(), "las páginas nuevas van en blanco");
}

/// Those of an ODG that was opened had the places of a title and a text.
#[test]
fn a_new_page_of_an_odg_is_blank() {
    let d = testdir::TempDir::new("drawing-new-page");
    let path = d.join("plan.odg");
    std::fs::write(&path, odf::slides::from_pptx_drawing(&presentation::edit::Editor::blank_drawing().bytes().unwrap()).unwrap().bytes).unwrap();
    let mut b = Bench::new();
    b.app.open(path);
    b.wait();
    b.app.drawing_op(OpD::NewPage);
    b.paint();
    assert_eq!((vd(&mut b).num(), vd(&mut b).current), (2, 1));
    assert!(vd(&mut b).shapes().is_empty());
}

#[test]
fn export_page_to_png_and_svg() {
    let mut b = drawing();
    draw_stroke(&mut b, 6, (100., 100.), (300., 200.));
    let d = testdir::TempDir::new("drawing-export");
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.drawing_op(OpD::Export(false)) else { panic!("pide dónde") };
    assert_eq!(name, "Dibujo 1-1.png");
    b.app.save_to(id, d.join("a.png"));
    let png = std::fs::read(d.join("a.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let im = image::load_from_memory(&png).unwrap();
    // The same export as RustyImpress: 1920 pixels wide.
    let (w, h) = vd(&mut b).sizes();
    assert_eq!((im.width(), im.height()), (1920, (1920. * h / w).round() as u32));
    assert!(w > h, "A4 apaisado");
    b.app.save_to(id, d.join("a.svg"));
    let svg = std::fs::read_to_string(d.join("a.svg")).unwrap();
    assert!(svg.starts_with("<?xml") && svg.contains("<path d=\"M"), "{}", &svg[..svg.len().min(400)]);
    // Exporting is a copy: the drawing is still unsaved and in memory.
    assert!(b.app.tabs[0].is_modified());
    std::fs::remove_dir_all(&d).unwrap();
}

/// Frame times while dragging on a busy page: `cargo test --release measure_drag -- --ignored --nocapture`.
#[test]
#[ignore]
fn measure_drag() {
    let mut b = drawing();
    let mut ids = vec![];
    for i in 0..120 {
        let (x, y) = (20. + (i % 12) as f32 * 66., 20. + (i / 12) as f32 * 56.);
        ids.push(draw_stroke(&mut b, [5, 6, 2][i % 3], (x, y), (x + 50., y + 40.)));
    }
    let measure = |b: &mut Bench, what: &str, a: (f32, f32), z: (f32, f32)| {
        b.app.move_to(a.0, a.1);
        b.app.press(a.0, a.1, Mods::default(), 1);
        let mut t = vec![];
        for k in 1..=60 {
            let q = (a.0 + (z.0 - a.0) * k as f32 / 60., a.1 + (z.1 - a.1) * k as f32 / 60.);
            let t0 = std::time::Instant::now();
            b.app.move_to(q.0, q.1);
            b.paint();
            t.push(t0.elapsed().as_secs_f64() * 1000.);
        }
        b.app.release(z.0, z.1);
        t.sort_by(f64::total_cmp);
        println!("{what}: mediana {:.2} ms, peor {:.2} ms", t[30], t[59]);
    };
    let c = pant(&mut b, (45., 40.));
    measure(&mut b, "mover una forma entre 120", c, (c.0 + 300., c.1 + 200.));
    tool(&mut b, 5);
    let (p, q) = (pant(&mut b, (300., 300.)), pant(&mut b, (500., 450.)));
    measure(&mut b, "dibujar un rectángulo", p, q);
    tool(&mut b, 4);
    measure(&mut b, "mano alzada", p, q);
    let f = shape(&mut b, ids[0]);
    vd(&mut b).sel = vec![ids[0]];
    b.paint();
    let handle = pant(&mut b, (f.bbox[0] + f.bbox[2] / 2., f.bbox[1]));
    measure(&mut b, "girar", (handle.0, handle.1 - 22.), (handle.0 + 200., handle.1 + 100.));
}

#[test]
fn save_odg_and_reopen_it() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (250., 200.));
    let e = draw_stroke(&mut b, 6, (500., 100.), (650., 220.));
    draw_stroke(&mut b, 3, (200., 150.), (580., 160.));
    let t = draw_stroke(&mut b, 8, (100., 400.), (400., 450.));
    assert!(vd(&mut b).text.as_ref().is_some_and(|x| x.shape == t));
    for c in "Esquema".chars() {
        b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
    b.key(Key::Esc, false);
    vd(&mut b).sel = vec![r];
    b.app.make(Action::Impress(Op::Rotate(30)));
    b.app.drawing_op(OpD::NewPage);
    b.app.drawing_op(OpD::Tool(DrawCmd::Shape(5, 1)));
    let (p, q) = (pant(&mut b, (300., 200.)), pant(&mut b, (400., 300.)));
    drag(&mut b, p, q, 3);
    let d = testdir::TempDir::new("drawing-odg");
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.make(Action::SaveAs) else { panic!("pide dónde") };
    assert_eq!(name, "Dibujo 1.odg");
    // Without an extension it gets the drawing's.
    b.app.save_to(id, d.join("esquema"));
    let path = d.join("esquema.odg");
    assert_eq!(b.app.tabs[0].path, path, "{:?}", b.app.tabs[0].note);
    assert!(!b.app.tabs[0].is_modified());
    assert_eq!(crate::formats::odf(&path), Some(odf::Kind::Drawing));
    // With that of another kind of document, its own instead; one that is only part of the name stays.
    for (given, saved) in [("otro.pptx", "otro.odg"), ("plano v1.2", "plano v1.2.odg")] {
        b.app.save_to(id, d.join(given));
        assert_eq!(b.app.tabs[0].path, d.join(saved), "{:?}", b.app.tabs[0].note);
    }
    // Never over a file that was not chosen.
    std::fs::write(d.join("hecho.odg"), "x").unwrap();
    b.app.save_to(id, d.join("hecho.pptx"));
    assert_eq!(std::fs::read(d.join("hecho.odg")).unwrap(), b"x");
    if let Some(copy) = std::env::var_os("RUSTYDRAW_COPIA") {
        std::fs::copy(&path, copy).unwrap();
    }
    // Opened again: still a drawing, two pages, glued connector and rotation kept.
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    assert!(vd(&mut b).is_drawing(), "{:?}", b.app.tabs[0].note);
    assert_eq!(vd(&mut b).num(), 2);
    b.app.prepare_slides().unwrap();
    let s = slide(&mut b);
    assert!(s.contains("stCxn") && s.contains("endCxn") && s.contains(">Esquema<") && s.contains("rot=\"1800000\""), "{s}");
    b.paint();
    let fs: Vec<ShapeView> = vd(&mut b).shapes().to_vec();
    assert_eq!(fs.len(), 4);
    let _ = e;
    // Moving the rectangle still drags the connector.
    let rect = fs.iter().find(|f| !f.line && f.rotation != 0.).expect("el rectángulo girado").clone();
    let con = fs.iter().find(|f| f.line).unwrap().id;
    let before = ends(&shape(&mut b, con));
    let (p, q) = (pant(&mut b, center(&rect)), pant(&mut b, (center(&rect).0, center(&rect).1 + 150.)));
    drag(&mut b, p, q, 4);
    let after = ends(&shape(&mut b, con));
    assert!((after[0].1 - before[0].1 - 150.).abs() < 2., "{before:?} {after:?}");
    // Saved over the ODG it came from.
    b.key(Key::Char('s'), true);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert_eq!(crate::formats::odf(&path), Some(odf::Kind::Drawing));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn recovery_copy_comes_back_as_drawing() {
    let mut b = drawing();
    draw_stroke(&mut b, 5, (100., 100.), (200., 200.));
    let bytes = b.app.tabs[0].bytes().unwrap();
    let id = b.app.tab_from_bytes("Dibujo 1".into(), "odg", bytes).unwrap();
    let i = b.app.tabs.iter().position(|p| p.id == id).unwrap();
    assert!(matches!(&b.app.tabs[i].view, View::Slides(v) if v.is_drawing() && v.without_notes));
}

/// The box of an elbow that leaves its shapes up or down is turned; its label is not.
#[test]
fn the_label_of_a_vertical_connector_is_level() {
    let connector = |more: &str| format!(r#"<draw:connector draw:style-name="k" draw:type="standard" draw:start-shape="a" draw:start-glue-point="2" draw:end-shape="b" draw:end-glue-point="0" svg:x1="6cm" svg:y1="4cm" svg:x2="6cm" svg:y2="12cm"{more}><text:p>No way</text:p></draw:connector>"#);
    let rect = |id: &str, y: u32| format!(r#"<draw:rect draw:id="{id}" svg:x="4cm" svg:y="{y}cm" svg:width="4cm" svg:height="2cm"/>"#);
    let page = format!("{}{}{}", rect("a", 2), rect("b", 12), connector(""));
    let x = format!(r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.graphics"><office:automatic-styles><style:style style:name="k" style:family="graphic"><style:graphic-properties draw:textarea-horizontal-align="center"/></style:style><style:page-layout style:name="PM"><style:page-layout-properties fo:page-width="20cm" fo:page-height="20cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM"/></office:master-styles><office:body><office:drawing><draw:page draw:name="P" draw:master-page-name="M">{page}</draw:page></office:drawing></office:body></office:document>"#);
    let d = testdir::TempDir::new("connector-label");
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("label.fodg");
    std::fs::write(&path, x).unwrap();
    let mut b = Bench::new();
    b.app.open(path);
    b.wait();
    b.app.prepare_slides().unwrap();
    b.paint();
    let f = vd(&mut b).shapes().iter().find(|f| f.line).expect("the connector").clone();
    assert!(f.rotation != 0. && f.text_rotation() == 0.);
    let level = |v: &[Command]| v.iter().filter(|c| matches!(c, Command::Text { rotation, .. } if *rotation == 0.)).count();
    let mut fonts = render::Fonts::default();
    let q = vd(&mut b).editor.as_mut().unwrap().draw_shape(0, f.id, &mut fonts).unwrap().0;
    // In one line: LibreOffice does not wrap it, however narrow the connector is.
    assert!(level(&q) == 1 && !q.iter().any(|c| matches!(c, Command::Text { rotation, .. } if *rotation != 0.)));
    // Centred on the line, at its beginning, as LibreOffice has it with that style, which its own connectors have.
    let h = f.text.as_ref().unwrap().checkpoints.clone();
    let (line, top) = (6. * 72. / 2.54, 4. * 72. / 2.54);
    let end = h.last().unwrap();
    assert!(((h[0].x + end.x + end.x_of(end.end)) / 2. - line).abs() < 1. && h[0].x < line - 10. && h[0].y > top && h[0].y < top + 12., "{h:?}");
    // The cursor stands and goes where the click says; the selection shows.
    let last = h.last().unwrap();
    let at = vd(&mut b).pos_at(f.id, last.x + last.x_of(last.end) - 0.5, last.y + last.h / 2.);
    assert_eq!(at.i, 6);
    let first = vd(&mut b).pos_at(f.id, h[0].x, h[0].y + 2.);
    assert_eq!(first.i, 0);
    vd(&mut b).write_to(f.id, Some(at), at);
    b.app.paste("!");
    b.paint();
    let v = vd(&mut b);
    let tv = v.shape(f.id).unwrap().text.clone().unwrap();
    assert_eq!(tv.checkpoints.iter().map(|h| h.log.as_str()).collect::<String>(), "No way!");
    assert!(tv.upright);
    // Kept in ODG as it was, with nothing added; other formats are refused, and nothing is written.
    let odg = d.join("label.odg");
    b.app.convert_to(&odg).unwrap();
    let mut q = ooxml::Package::open(&odg).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let i = x.find("<draw:connector").unwrap();
    let tag = &x[i..i + x[i..].find('>').unwrap()];
    assert!(x.contains("No way!") && !tag.contains("transform") && !x.contains("writing-mode") && !x.contains("text-rotate"), "{x}");
    let before = std::fs::read_dir(&d).unwrap().count();
    for ext in ["pptx", "docx", "ppt", "nothing"] {
        let e = b.app.convert_to(&d.join(format!("label.{ext}"))).unwrap_err();
        assert!(e.contains(ext) && e.contains(".odg"), "{e}");
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), before);
}

#[path = "impress/draw_tools_tests.rs"]
mod tools;

/// A text box with `s` written in it, in small capitals or not.
fn written(s: &str, capitals: bool) -> (Bench, u32) {
    let mut b = drawing();
    let id = draw_stroke(&mut b, 8, (100., 100.), (500., 200.));
    if capitals {
        b.app.key(Key::Char('k'), Mods { ctrl: true, shift: true, alt: false }, None);
    }
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(c.encode_utf8(&mut [0; 4])));
    }
    b.paint();
    (b, id)
}
/// `ß` takes two capitals, and what came after it was one letter off: with Arabic digits, inside
/// one of them. The arrow after that closed the program.
#[test]
fn the_cursor_is_never_inside_a_letter() {
    for s in ["ß A١B c", "ß a١b c", "ßa١b c", "ﬁn á١٢b é e", "é١٢ß١ñ x", "ı ŉ١a", "año 1º"] {
        for capitals in [false, true] {
            let (mut b, id) = written(s, capitals);
            let f = shape(&mut b, id);
            let t = f.text.clone().unwrap();
            assert!(!t.checkpoints.is_empty());
            for h in &t.checkpoints {
                assert!(s.is_char_boundary(h.begin) && s.is_char_boundary(h.end), "{s} {capitals}: {}..{}", h.begin, h.end);
                // What is drawn there is those letters, and no others.
                let own = if capitals { s[h.begin..h.end].to_uppercase() } else { s[h.begin..h.end].into() };
                assert_eq!(h.shape.text.to_string(), own, "{s} {capitals}: {}..{}", h.begin, h.end);
            }
            for x in 0..120 {
                let at = (f.bbox[0] + x as f32 * 3., center(&f).1);
                let i = vd(&mut b).pos_at(id, at.0, at.1).i;
                assert!(s.is_char_boundary(i), "{s} {capitals}: {i}");
                let p = pant(&mut b, at);
                for (k, m) in [(Key::Left, Mods { shift: true, ..Mods::default() }), (Key::Right, Mods { ctrl: true, ..Mods::default() })] {
                    // Once to put the cursor, and twice to choose the word.
                    for times in 1..=2 {
                        b.app.press(p.0, p.1, Mods::default(), times);
                        b.app.release(p.0, p.1);
                    }
                    b.app.key(k, m, None);
                }
            }
        }
    }
}
/// Up and down go to the place that is seen above or below.
#[test]
fn up_and_down_among_letters_of_several_bytes() {
    let (mut b, _) = written("ß A١B c ß A١B c", true);
    for k in [Key::Up, Key::Left, Key::Down, Key::Right, Key::Up, Key::Backspace, Key::Down, Key::Delete] {
        b.app.key(k, Mods { shift: matches!(k, Key::Left | Key::Right), ..Mods::default() }, None);
        b.paint();
    }
}

#[test]
fn a_page_as_a_picture_has_no_edge_of_the_background() {
    let p = Page { width: 960., height: 540., commands: vec![Command::Rect { x: 0., y: 0., w: 960., h: 540., color: 0x0B3C5D }], ..Default::default() };
    for w in 100..180usize {
        let h = (w as f32 * 540. / 960.).round() as usize;
        let m = Map::from_page(&p, w, h, 0xFFFFFF, &mut Painter::default());
        assert!(m.px.iter().all(|c| c & 0xFFFFFF == 0x0B3C5D), "{w} × {h}");
    }
    // Another shape keeps its margins.
    let m = Map::from_page(&p, 100, 100, 0xFFFFFF, &mut Painter::default());
    assert_eq!((m.px[50] & 0xFFFFFF, m.px[50 * 100 + 50] & 0xFFFFFF), (0xFFFFFF, 0x0B3C5D));
}

/// One that is dragged on its own goes with the mouse and lets go of what stays; with what it joins, it does not.
#[test]
fn a_connector_dragged_alone_lets_go() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (250., 200.));
    let e = draw_stroke(&mut b, 6, (500., 100.), (650., 220.));
    let c = draw_stroke(&mut b, 3, (200., 150.), (580., 160.));
    let joins = |b: &mut Bench| vd(b).editor.as_mut().unwrap().joins(0, c).map(|u| u.map(|u| u.shape));
    let was = ends(&shape(&mut b, c));
    assert_eq!(joins(&mut b), [Some(r), Some(e)]);
    let mid = (was[0].0 + 60., was[0].1);
    for (sel, left) in [(vec![c, r], [Some(r), None]), (vec![c], [None, None])] {
        vd(&mut b).sel = sel;
        b.paint();
        let (from, to) = (pant(&mut b, mid), pant(&mut b, (mid.0 + 20., mid.1 + 90.)));
        drag(&mut b, from, to, 4);
        let now = ends(&shape(&mut b, c));
        assert!(near(now[1], (was[1].0 + 20., was[1].1 + 90.), 1.5), "{was:?} {now:?}");
        assert_eq!(joins(&mut b), left);
        b.app.make(Action::Undo);
        assert_eq!(joins(&mut b), [Some(r), Some(e)]);
        assert_eq!(ends(&shape(&mut b, c)), was);
    }
}
/// What a connector joins is moved, sized and turned, on its own, with the other one or inside a group: its ends stay on
/// their sites, those that are dragged go where the drag shows, and undoing it leaves all as it was.
#[test]
fn connectors_follow_every_drag() {
    use presentation::edit::{ConnectorKind, Union};
    let mut seed = 5u64;
    let mut dice = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for kind in [ConnectorKind::Straight, ConnectorKind::Standard, ConnectorKind::Curved] {
        for grouped in [false, true] {
            let mut b = drawing();
            let r = draw_stroke(&mut b, 5, (150., 150.), (270., 230.));
            let e = draw_stroke(&mut b, 6, (450., 250.), (560., 350.));
            let (rv, ev) = (shape(&mut b, r), shape(&mut b, e));
            let c = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insertar_conector(0, shape_pos(&rv, 3), shape_pos(&ev, 0), ["none", "triangle"], [Some(Union { shape: r, position: 3 }), Some(Union { shape: e, position: 0 })], kind)).unwrap();
            b.paint();
            if grouped {
                let boxes = [r, e, c].map(|id| (id, shape(&mut b, id).bbox));
                let g = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().group_shapes(0, &boxes)).unwrap();
                b.paint();
                vd(&mut b).sel = vec![g];
                b.app.make(Action::Impress(Op::Extra(OpX::Obj(OpO::EnterGroup))));
                b.paint();
            }
            for round in 0..40 {
                let together = round % 3 == 2;
                let one = [r, e][dice(2)];
                vd(&mut b).sel = if together { vec![r, e] } else { vec![one] };
                b.paint();
                let what = dice(3);
                let v = vd(&mut b);
                let f = v.shape(one).unwrap().clone();
                let from = match what {
                    0 => { let c = center(&f); v.to_screen(None, (c.0 + 15., c.1 + 12.)) }
                    _ if together => {
                        let find = |k: bool| (0..900i32).step_by(4).flat_map(|y| (0..1180i32).step_by(4).map(move |x| (x as f32, y as f32))).find(|p| v.together_grip(p.0, p.1).is_some_and(|g| matches!(g, Gesture::TurnAll { .. }) == k));
                        let Some(p) = find(what == 2) else { continue };
                        p
                    }
                    1 => v.handles(&f)[dice(8)],
                    _ => v.rotation_handle(&f).unwrap(),
                };
                let to = (from.0 + dice(120) as f32 - 60., from.1 + dice(120) as f32 - 60.);
                let boxes = |b: &mut Bench| [r, e, c].map(|id| { let f = shape(b, id); (f.bbox.map(|x| (x * 10.).round()), (f.rotation * 10.).round(), f.flip) });
                let was = boxes(&mut b);
                b.app.move_to(from.0, from.1);
                b.app.press(from.0, from.1, Mods::default(), 1);
                b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
                b.app.move_to(to.0, to.1);
                b.paint();
                let goes = b.app.dragged_to();
                b.app.release(to.0, to.1);
                b.paint();
                let say = format!("{kind:?} grouped {grouped} round {round}: {what} together {together}");
                for (id, [x, y, w, h, g]) in goes {
                    let f = shape(&mut b, id);
                    assert!([x, y, w, h].iter().zip(f.bbox).all(|(a, b)| (a - b).abs() < 0.6) && ((g - f.rotation + 180.).rem_euclid(360.) - 180.).abs() < 0.6, "{say}: {:?} {}, and it was to go to {:?}", f.bbox, f.rotation, [x, y, w, h, g]);
                }
                let line = shape(&mut b, c);
                let joins = vd(&mut b).editor.as_mut().unwrap().joins(0, c);
                for (k, p) in ends(&line).into_iter().enumerate() {
                    let j = joins[k].unwrap_or_else(|| panic!("{say}: end {k} is loose"));
                    let site = shape_pos(&shape(&mut b, j.shape), j.position);
                    assert!(near(p, site, 1.), "{say}: end {k} at {p:?}, its site at {site:?}");
                }
                let now = boxes(&mut b);
                if now != was {
                    b.app.make(Action::Undo);
                    assert_eq!(boxes(&mut b), was, "{say} undone");
                    b.app.make(Action::Redo);
                    assert_eq!(boxes(&mut b), now, "{say} done again");
                }
            }
        }
    }
}
