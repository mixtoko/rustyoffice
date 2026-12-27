//! RustyDraw tools added in `impress/draw_*.rs`, from the user's side.
use super::stroke::{ends, DrawCmd};
use super::*;
use crate::ui::tests::Bench;

fn drawing() -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    b
}
fn vd(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().expect("not a drawing")
}
fn screen(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    let s = vd(b).position;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn drag(b: &mut Bench, a: (f32, f32), z: (f32, f32)) {
    let (a, z) = (screen(b, a), screen(b, z));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, Mods::default(), 1);
    for k in 1..=5 {
        let t = k as f32 / 5.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn tool(b: &mut Bench, k: u8) {
    b.app.make(Action::Impress(Op::Drawing(OpD::Herr(k))));
}
fn cmd(c: DrawCmd) -> Action {
    Action::Impress(Op::Drawing(OpD::Tool(c)))
}
fn slide(b: &mut Bench) -> String {
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    let i = vd(b).current + 1;
    String::from_utf8(q.part(&format!("ppt/slides/slide{i}.xml")).unwrap()).unwrap()
}
fn menu_texts(b: &Bench) -> Vec<String> {
    match &b.app.menu {
        Some(bar::Menu { what: bar::List::Options(v), .. }) => v.iter().map(|o| o.text.clone()).collect(),
        _ => vec![],
    }
}
/// Two rectangles side by side; returns their ids.
fn two_boxes(b: &mut Bench) -> (u32, u32) {
    tool(b, 5);
    drag(b, (100., 100.), (250., 200.));
    let r1 = vd(b).sel[0];
    tool(b, 5);
    drag(b, (500., 300.), (650., 400.));
    (r1, vd(b).sel[0])
}

#[test]
fn connector_kinds_from_the_toolbar_and_the_context_menu() {
    let mut b = drawing();
    let (r1, r2) = two_boxes(&mut b);
    // Standard (elbow) by default, as in LibreOffice.
    tool(&mut b, 3);
    drag(&mut b, (200., 150.), (580., 350.));
    let c = vd(&mut b).sel[0];
    assert!(slide(&mut b).contains("prst=\"bentConnector3\""), "{}", slide(&mut b));
    // The kind menu next to the tool: curved, and the tool is picked.
    b.action(cmd(DrawCmd::ConnectorMenu));
    assert_eq!(menu_texts(&b).len(), 3);
    assert!(menu_texts(&b)[0].starts_with('✓'));
    vd(&mut b).sel.clear();
    b.action(cmd(DrawCmd::Connector(2)));
    assert!(vd(&mut b).tool().is_some(), "the connector tool is on");
    drag(&mut b, (240., 110.), (520., 320.));
    let c2 = vd(&mut b).sel[0];
    assert_ne!(c, c2);
    assert!(slide(&mut b).contains("curvedConnector"));
    // Right click on the first connector offers the kinds; straight changes it in one step.
    b.paint();
    let f = vd(&mut b).shape(c).unwrap().clone();
    let [p, q] = ends(&f);
    let mid = screen(&mut b, ((p.0 + q.0) / 2., p.1));
    vd(&mut b).sel = vec![c];
    b.app.right_click(mid.0, mid.1);
    assert!(menu_texts(&b).iter().any(|t| t.contains("Conector recto")), "{:?}", menu_texts(&b));
    b.app.menu = None;
    vd(&mut b).sel = vec![c];
    b.app.drawing_op(OpD::Tool(DrawCmd::Connector(1)));
    let s = slide(&mut b);
    assert_eq!(s.matches("straightConnector1").count(), 1, "{s}");
    // Moving a box keeps both connectors glued.
    vd(&mut b).sel = vec![r2];
    b.app.drawing_op(OpD::Align(0));
    assert!(slide(&mut b).contains("stCxn") && vd(&mut b).shape(r1).is_some());
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert!(slide(&mut b).contains("bentConnector3"));
}

#[test]
fn shape_gallery_picks_any_group() {
    let mut b = drawing();
    b.action(Action::Impress(Op::Drawing(OpD::ShapesMenu)));
    assert!(matches!(b.app.menu, Some(bar::Menu { what: bar::List::Gallery(0), .. })));
    // Another group keeps the gallery open, on that group.
    b.action(cmd(DrawCmd::Gallery(3)));
    assert!(matches!(b.app.menu, Some(bar::Menu { what: bar::List::Gallery(3), .. })));
    b.action(cmd(DrawCmd::Shape(3, 2)));
    assert!(b.app.menu.is_none());
    drag(&mut b, (300., 200.), (400., 280.));
    assert!(slide(&mut b).contains("prst=\"flowChartDecision\""));
    // The gallery opens again on the last group, with that shape marked.
    b.action(Action::Impress(Op::Drawing(OpD::ShapesMenu)));
    assert!(matches!(b.app.menu, Some(bar::Menu { what: bar::List::Gallery(3), .. })));
    // With the keyboard: the group above, its second shape of the second row, in the middle.
    for k in [Key::Up, Key::Right, Key::Right, Key::Down] {
        b.key(k, false);
    }
    assert!(matches!(b.app.menu, Some(bar::Menu { what: bar::List::Gallery(2), which: Some(7), .. })));
    b.key(Key::Enter, false);
    assert!(b.app.menu.is_none());
    b.key(Key::Enter, false);
    assert!(slide(&mut b).contains(&format!("prst=\"{}\"", super::stroke::LIBRARY[2].1[7].1)));
    assert!(vd(&mut b).sel.len() == 1 && vd(&mut b).tool().is_none());
    // Every shape of the library is drawn by the geometry engine.
    for (g, (_, v)) in super::stroke::LIBRARY.iter().enumerate() {
        for (k, (n, prst)) in v.iter().enumerate() {
            assert!(render::geometry::preset(prst, &|_| None, 40., 30.).is_some_and(|t| !t.is_empty()), "{g}.{k} {n} {prst}");
        }
    }
}

/// Opens the fill menu from the toolbar and clicks the entry with that text.
fn fill(b: &mut Bench, text: &str) {
    b.action(cmd(DrawCmd::FillMenu));
    b.paint();
    let k = menu_texts(b).iter().position(|t| t == text).unwrap_or_else(|| panic!("{text} not in the menu")) as u8;
    b.action(cmd(DrawCmd::Fill(k)));
}

#[test]
fn fill_styles_from_the_toolbar_menu() {
    let mut b = drawing();
    let (r1, _) = two_boxes(&mut b);
    vd(&mut b).sel = vec![r1];
    fill(&mut b, "Degradado radial");
    assert!(slide(&mut b).contains("path=\"circle\""));
    fill(&mut b, "Transparencia del 50 %");
    assert_eq!(slide(&mut b).matches("<a:alpha val=\"50000\"/>").count(), 2);
    fill(&mut b, "Cuadrícula diagonal");
    assert!(slide(&mut b).contains("prst=\"diagCross\""));
    b.paint();
    // One undo step each.
    b.app.make(Action::Undo);
    assert!(!slide(&mut b).contains("diagCross"));
    // Nothing chosen: says so.
    vd(&mut b).sel.clear();
    fill(&mut b, "Color liso");
    assert!(b.app.tabs[b.app.current].note.is_some());
}
#[test]
fn page_dialog_names_and_resizes_the_page() {
    use super::super::dialog::Act;
    let mut b = drawing();
    let (w, h) = vd(&mut b).sizes();
    assert!(w > h, "landscape by default");
    b.app.make(cmd(DrawCmd::PageDialog));
    let d = b.app.dialog.as_mut().expect("dialog open");
    d.set(10, "Planta baja");
    // A4, portrait.
    b.app.dialog_action(Act::Choose(11, 4));
    b.app.dialog_action(Act::Choose(12, 0));
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let (w, h) = vd(&mut b).sizes();
    assert!((w - 595.3).abs() < 0.5 && (h - 841.9).abs() < 0.5, "{w}x{h}");
    assert!(slide(&mut b).contains("<p:cSld name=\"Planta baja\""));
    b.paint();
    // Custom size in centimetres.
    b.app.make(cmd(DrawCmd::PageDialog));
    b.app.dialog_action(Act::Choose(11, 10));
    let d = b.app.dialog.as_mut().unwrap();
    d.set(13, "30");
    d.set(14, "20,5");
    b.app.dialog_action(Act::Accept);
    let (w, h) = vd(&mut b).sizes();
    assert!((w - 850.4).abs() < 0.5 && (h - 581.1).abs() < 0.5, "{w}x{h}");
    // Too small: the dialog stays open.
    b.app.make(cmd(DrawCmd::PageDialog));
    b.app.dialog_action(Act::Choose(11, 10));
    b.app.dialog.as_mut().unwrap().set(13, "1");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some());
    b.app.dialog_action(Act::Cancel);
    // Accepting it as it opened is no step.
    b.app.make(cmd(DrawCmd::PageDialog));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    // Undo goes back, a dialog at a time.
    b.app.make(Action::Undo);
    assert!(slide(&mut b).contains("Planta baja"));
    b.app.make(Action::Undo);
    assert!(!slide(&mut b).contains("Planta baja"));
    assert!(vd(&mut b).sizes().0 > vd(&mut b).sizes().1);
}

#[test]
fn layers_dialog_hides_locks_and_moves_shapes() {
    use super::super::dialog::{Act, Control};
    let mut b = drawing();
    let (r1, r2) = two_boxes(&mut b);
    vd(&mut b).sel = vec![r1];
    b.app.make(cmd(DrawCmd::LayersDialog));
    b.app.dialog.as_mut().expect("dialog open").set(10, "Bocetos");
    b.app.dialog_action(Act::Button(11));
    b.app.dialog.as_mut().unwrap().set(10, "Bocetos");
    b.app.dialog_action(Act::Button(11));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "no two layers with one name");
    // Move the first box to the new layer: one step, once accepted.
    b.app.dialog_action(Act::Button(23));
    b.app.dialog.as_mut().unwrap().set(10, "");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert!(slide(&mut b).contains("layer=\"Bocetos\""), "{}", slide(&mut b));
    b.paint();
    let n = vd(&mut b).shapes().len();
    // What is chosen says which layer it is in, and only offers the others.
    let here = |b: &Bench| {
        let d = b.app.dialog.as_ref().unwrap();
        let rows = d.content().rows(d);
        rows.iter().map(|r| r.iter().any(|c| matches!(c, Control::Idle(_)))).take(2).collect::<Vec<_>>()
    };
    for (sel, at) in [(vec![r1], [false, true]), (vec![r2], [true, false]), (vec![r1, r2], [false; 2]), (vec![], [false; 2])] {
        vd(&mut b).sel = sel;
        b.app.make(cmd(DrawCmd::LayersDialog));
        assert_eq!(here(&b), at);
        b.app.dialog_action(Act::Cancel);
    }
    // Hide it: the box is neither drawn nor chosen.
    b.app.make(cmd(DrawCmd::LayersDialog));
    b.app.dialog_action(Act::Toggle(20));
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert_eq!(vd(&mut b).shapes().len(), n - 1);
    assert!(vd(&mut b).shapes().iter().all(|f| f.id != r1));
    b.app.make(Action::All);
    assert_eq!(vd(&mut b).sel, vec![r2]);
    // Undo shows it again.
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(vd(&mut b).shapes().len(), n);
}

#[test]
fn dimension_line_tool() {
    let mut b = drawing();
    b.action(cmd(DrawCmd::MeasureTool));
    assert!(vd(&mut b).tool().is_some());
    drag(&mut b, (100., 300.), (100. + 72. / 2.54 * 5., 300.));
    let s = slide(&mut b);
    assert!(s.contains(" measure=\"") && s.matches("type=\"triangle\"").count() == 2, "{s}");
    b.paint();
    let mut f = render::Fonts::default();
    let p = vd(&mut b).page(0, &mut f).unwrap();
    assert!(p.commands.iter().any(|o| matches!(o, Command::Text { shape, .. } if &*shape.text == "5 cm")));
    // One per pick, like the other tools; then the line tool draws plain lines again.
    assert!(vd(&mut b).tool().is_none());
    tool(&mut b, 1);
    drag(&mut b, (100., 400.), (300., 400.));
    assert_eq!(slide(&mut b).matches(" measure=\"").count(), 1);
}

#[test]
fn export_the_selection_cropped() {
    let mut b = drawing();
    let (r1, _) = two_boxes(&mut b);
    let d = testdir::TempDir::new("draw-selection");
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.tabs[0].id;
    // Nothing chosen: says so and asks nothing.
    vd(&mut b).sel.clear();
    assert!(b.app.drawing_op(OpD::Tool(DrawCmd::ExportSelection(false))).is_none());
    vd(&mut b).sel = vec![r1];
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.drawing_op(OpD::Tool(DrawCmd::ExportSelection(false))) else { panic!("asks where") };
    assert!(name.ends_with("-seleccion.png"), "{name}");
    b.app.save_to(id, d.join("a.png"));
    let im = image::load_from_memory(&std::fs::read(d.join("a.png")).unwrap()).unwrap();
    // The first box is 150 x 100 points; 300 dpi with a small margin.
    let k = 300. / 72.;
    assert_eq!((im.width(), im.height()), (((150. + 12.) * k as f32).round() as u32, ((100. + 12.) * k as f32).round() as u32));
    let px = im.to_rgba8();
    assert_eq!((px.get_pixel(2, 2).0[3], px.get_pixel(im.width() / 2, im.height() / 2).0[3]), (0, 255), "only the shape is opaque");
    b.app.drawing_op(OpD::Tool(DrawCmd::ExportSelection(true)));
    b.app.save_to(id, d.join("a.svg"));
    let svg = std::fs::read_to_string(d.join("a.svg")).unwrap();
    assert!(svg.contains("width=\"162") || svg.contains("162pt") || svg.contains("viewBox=\"0 0 162"), "{}", &svg[..svg.len().min(300)]);
    // The page export after it is the whole page again.
    b.app.drawing_op(OpD::Export(false));
    b.app.save_to(id, d.join("b.png"));
    assert_eq!(image::load_from_memory(&std::fs::read(d.join("b.png")).unwrap()).unwrap().width(), 1920);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn moving_snaps_to_other_shapes_with_guides() {
    let mut b = drawing();
    let (r1, r2) = two_boxes(&mut b);
    b.app.make(obj(OpO::Snap(stroke::draw_snap::SnapCmd::Shapes)));
    // Box 2 (500, 300) is dragged left so its left edge lands 2 points off box 1's (100).
    vd(&mut b).sel = vec![r2];
    let (a, z) = (screen(&mut b, (560., 350.)), screen(&mut b, (162., 392.)));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, Mods::default(), 1);
    for k in 1..=5 {
        let t = k as f32 / 5.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
    }
    assert!(vd(&mut b).extra.snaps.marks.iter().any(|g| g.0 && (g.1 - 100.).abs() < 0.01), "a vertical guide at x = 100");
    b.paint();
    b.app.release(z.0, z.1);
    b.paint();
    let c = vd(&mut b).shape(r2).unwrap().bbox;
    assert!((c[0] - 100.).abs() < 0.01, "snapped: {c:?}");
    assert!((c[1] - 342.).abs() < 0.01, "nothing to snap to vertically: {c:?}");
    // Switched off, it stays where it is dropped.
    b.app.make(Action::Undo);
    b.app.make(obj(OpO::Snap(stroke::draw_snap::SnapCmd::Shapes)));
    vd(&mut b).sel = vec![r2];
    drag(&mut b, (560., 350.), (162., 392.));
    let c = vd(&mut b).shape(r2).unwrap().bbox;
    assert!((c[0] - 102.).abs() < 0.5, "{c:?}");
    let _ = r1;
}

#[test]
fn svg_files_come_in_as_editable_shapes() {
    let mut b = drawing();
    let tmp = testdir::TempDir::new("draw-svg");
    let r = tmp.join("shapes.svg");
    std::fs::write(&r, br##"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="1000"><rect width="1000" height="1000" fill="#336699"/><circle cx="3500" cy="500" r="500" fill="none" stroke="red"/><text x="1200" y="500" font-size="200">Solar</text><image width="9" height="9"/></svg>"##).unwrap();
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::Image(t)) = b.app.make(Action::Image) else { panic!("asks for a file") };
    assert_eq!(t, id);
    b.app.handle_event(Event::Image(id, r.clone()));
    std::fs::remove_file(&r).unwrap();
    b.paint();
    let sel = vd(&mut b).sel.clone();
    assert_eq!(sel.len(), 3, "the shapes and the text, chosen");
    let s = slide(&mut b);
    assert_eq!(s.matches("<a:custGeom>").count(), 2, "{s}");
    assert!(s.contains("336699") && s.contains("FF0000"));
    // Shrunk to fit the page, and centred; the letters too.
    let (sw, sh) = vd(&mut b).sizes();
    let size: f32 = s.split("<a:t>Solar").next().unwrap().rsplit("sz=\"").next().unwrap().split('"').next().unwrap().parse().unwrap();
    assert!((size / 100. - 200. * sw * 0.9 / 4000.).abs() < 0.1, "{size} {sw}");
    let bboxes: Vec<[f32; 4]> = sel.iter().map(|i| vd(&mut b).shape(*i).unwrap().bbox).collect();
    let (x0, x1) = (bboxes.iter().map(|c| c[0]).fold(f32::MAX, f32::min), bboxes.iter().map(|c| c[0] + c[2]).fold(f32::MIN, f32::max));
    assert!((x1 - x0 - sw * 0.9).abs() < 1. && ((x0 + x1) / 2. - sw / 2.).abs() < 1., "{bboxes:?} {sw}x{sh}");
    assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains('1')), "one element skipped: {:?}", b.app.tabs[0].note);
    // One undo step.
    b.app.make(Action::Undo);
    assert!(!slide(&mut b).contains("custGeom"));
}

/// Typing in a box as shapes are drawn, filled with the blue of the cursor: it stands out all the same.
#[test]
fn the_text_cursor_is_seen_over_the_blue_of_shapes() {
    use render::Command;
    let mut b = drawing();
    let (r1, _) = two_boxes(&mut b);
    vd(&mut b).sel = vec![r1];
    b.app.key(Key::F2, Mods::default(), None);
    for c in "ab".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    let edged = |b: &mut Bench| {
        let mut o = vec![];
        let v = vd(b);
        let shape = v.shape(r1).unwrap().clone();
        v.text_marks(&mut o, &shape);
        o
    };
    let o = edged(&mut b);
    let Some([Command::Line { thickness: w, color: 0xFFFFFF, .. }, Command::Line { thickness: n, .. }]) = o.get(o.len() - 2..) else { panic!("no cursor") };
    assert!(w > n);
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    assert!(matches!(edged(&mut b)[..], [Command::Overlay { color: 0xFFFFFF, .. }, Command::Overlay { .. }, ..]));
}
