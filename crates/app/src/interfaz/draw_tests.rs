//! RustyDraw tools added in `proyector/draw_*.rs`, from the user's side.
use super::trazo::{extremos, DrawCmd};
use super::*;
use crate::interfaz::pruebas::Banco;

fn drawing() -> Banco {
    let mut b = Banco::nuevo();
    b.app.nuevo_dibujo();
    b.pintar();
    b
}
fn vd(b: &mut Banco) -> &mut VistaLaminas {
    b.app.laminas().expect("not a drawing")
}
fn screen(b: &mut Banco, p: (f32, f32)) -> (f32, f32) {
    let s = vd(b).sitio;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn drag(b: &mut Banco, a: (f32, f32), z: (f32, f32)) {
    let (a, z) = (screen(b, a), screen(b, z));
    b.app.mover(a.0, a.1);
    b.app.pulsar(a.0, a.1, Mods::default(), 1);
    for k in 1..=5 {
        let t = k as f32 / 5.;
        b.app.mover(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.pintar();
    }
    b.app.soltar(z.0, z.1);
    b.pintar();
}
fn tool(b: &mut Banco, k: u8) {
    b.app.hacer(Accion::Proyector(Op::Dibujo(OpD::Herr(k))));
}
fn cmd(c: DrawCmd) -> Accion {
    Accion::Proyector(Op::Dibujo(OpD::Tool(c)))
}
fn slide(b: &mut Banco) -> String {
    let bytes = b.app.pestanas[b.app.actual].bytes().unwrap();
    let mut q = ooxml::Paquete::de_bytes(bytes).unwrap();
    let i = vd(b).actual + 1;
    String::from_utf8(q.parte(&format!("ppt/slides/slide{i}.xml")).unwrap()).unwrap()
}
fn menu_texts(b: &Banco) -> Vec<String> {
    match &b.app.menu {
        Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) => v.iter().map(|o| o.texto.clone()).collect(),
        _ => vec![],
    }
}
/// Two rectangles side by side; returns their ids.
fn two_boxes(b: &mut Banco) -> (u32, u32) {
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
    b.accion(cmd(DrawCmd::ConnectorMenu));
    assert_eq!(menu_texts(&b).len(), 3);
    assert!(menu_texts(&b)[0].starts_with('✓'));
    vd(&mut b).sel.clear();
    b.accion(cmd(DrawCmd::Connector(2)));
    assert!(vd(&mut b).herramienta().is_some(), "the connector tool is on");
    drag(&mut b, (240., 110.), (520., 320.));
    let c2 = vd(&mut b).sel[0];
    assert_ne!(c, c2);
    assert!(slide(&mut b).contains("curvedConnector"));
    // Right click on the first connector offers the kinds; straight changes it in one step.
    b.pintar();
    let f = vd(&mut b).forma(c).unwrap().clone();
    let [p, q] = extremos(&f);
    let mid = screen(&mut b, ((p.0 + q.0) / 2., p.1));
    vd(&mut b).sel = vec![c];
    b.app.pulsar_derecho(mid.0, mid.1);
    assert!(menu_texts(&b).iter().any(|t| t.contains("Conector recto")), "{:?}", menu_texts(&b));
    b.app.menu = None;
    vd(&mut b).sel = vec![c];
    b.app.op_dibujo(OpD::Tool(DrawCmd::Connector(1)));
    let s = slide(&mut b);
    assert_eq!(s.matches("straightConnector1").count(), 1, "{s}");
    // Moving a box keeps both connectors glued.
    vd(&mut b).sel = vec![r2];
    b.app.op_dibujo(OpD::Alinear(0));
    assert!(slide(&mut b).contains("stCxn") && vd(&mut b).forma(r1).is_some());
    b.tecla(Tecla::Letra('z'), true);
    b.tecla(Tecla::Letra('z'), true);
    assert!(slide(&mut b).contains("bentConnector3"));
}

#[test]
fn shape_gallery_picks_any_group() {
    let mut b = drawing();
    b.accion(Accion::Proyector(Op::Dibujo(OpD::MenuFormas)));
    assert!(matches!(b.app.menu, Some(barra::Menu { que: barra::Lista::Galeria(0), .. })));
    // Another group keeps the gallery open, on that group.
    b.accion(cmd(DrawCmd::Gallery(3)));
    assert!(matches!(b.app.menu, Some(barra::Menu { que: barra::Lista::Galeria(3), .. })));
    b.accion(cmd(DrawCmd::Shape(3, 2)));
    assert!(b.app.menu.is_none());
    drag(&mut b, (300., 200.), (400., 280.));
    assert!(slide(&mut b).contains("prst=\"flowChartDecision\""));
    // The gallery opens again on the last group, with that shape marked.
    b.accion(Accion::Proyector(Op::Dibujo(OpD::MenuFormas)));
    assert!(matches!(b.app.menu, Some(barra::Menu { que: barra::Lista::Galeria(3), .. })));
    // Every shape of the library is drawn by the geometry engine.
    for (g, (_, v)) in super::trazo::LIBRARY.iter().enumerate() {
        for (k, (n, prst)) in v.iter().enumerate() {
            assert!(dibujo::geometria::prefijada(prst, &|_| None, 40., 30.).is_some_and(|t| !t.is_empty()), "{g}.{k} {n} {prst}");
        }
    }
}

/// Opens the fill menu from the toolbar and clicks the entry with that text.
fn fill(b: &mut Banco, text: &str) {
    b.accion(cmd(DrawCmd::FillMenu));
    b.pintar();
    let k = menu_texts(b).iter().position(|t| t == text).unwrap_or_else(|| panic!("{text} not in the menu")) as u8;
    b.accion(cmd(DrawCmd::Fill(k)));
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
    b.pintar();
    // One undo step each.
    b.app.hacer(Accion::Deshacer);
    assert!(!slide(&mut b).contains("diagCross"));
    // Nothing chosen: says so.
    vd(&mut b).sel.clear();
    fill(&mut b, "Color liso");
    assert!(b.app.pestanas[b.app.actual].nota.is_some());
}
#[test]
fn page_dialog_names_and_resizes_the_page() {
    use super::super::dialogo::Act;
    let mut b = drawing();
    let (w, h) = vd(&mut b).medidas();
    assert!(w > h, "landscape by default");
    b.app.hacer(cmd(DrawCmd::PageDialog));
    let d = b.app.dialogo.as_mut().expect("dialog open");
    d.poner(10, "Planta baja");
    // A4, portrait.
    b.app.tocar_dialogo(Act::Elegir(11, 1));
    b.app.tocar_dialogo(Act::Elegir(12, 0));
    b.pintar();
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.is_none());
    let (w, h) = vd(&mut b).medidas();
    assert!((w - 595.3).abs() < 0.5 && (h - 841.9).abs() < 0.5, "{w}x{h}");
    assert!(slide(&mut b).contains("<p:cSld name=\"Planta baja\""));
    b.pintar();
    // Custom size in centimetres.
    b.app.hacer(cmd(DrawCmd::PageDialog));
    b.app.tocar_dialogo(Act::Elegir(11, 6));
    let d = b.app.dialogo.as_mut().unwrap();
    d.poner(13, "30");
    d.poner(14, "20,5");
    b.app.tocar_dialogo(Act::Aceptar);
    let (w, h) = vd(&mut b).medidas();
    assert!((w - 850.4).abs() < 0.5 && (h - 581.1).abs() < 0.5, "{w}x{h}");
    // Too small: the dialog stays open.
    b.app.hacer(cmd(DrawCmd::PageDialog));
    b.app.tocar_dialogo(Act::Elegir(11, 6));
    b.app.dialogo.as_mut().unwrap().poner(13, "1");
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.is_some());
    b.app.tocar_dialogo(Act::Cancelar);
    // Undo goes back, a dialog at a time.
    b.app.hacer(Accion::Deshacer);
    assert!(slide(&mut b).contains("Planta baja"));
    b.app.hacer(Accion::Deshacer);
    assert!(!slide(&mut b).contains("Planta baja"));
    assert!(vd(&mut b).medidas().0 > vd(&mut b).medidas().1);
}

#[test]
fn layers_dialog_hides_locks_and_moves_shapes() {
    use super::super::dialogo::Act;
    let mut b = drawing();
    let (r1, r2) = two_boxes(&mut b);
    vd(&mut b).sel = vec![r1];
    b.app.hacer(cmd(DrawCmd::LayersDialog));
    b.app.dialogo.as_mut().expect("dialog open").poner(10, "Bocetos");
    b.app.tocar_dialogo(Act::Boton(11));
    b.app.dialogo.as_mut().unwrap().poner(10, "Bocetos");
    b.app.tocar_dialogo(Act::Boton(11));
    assert!(b.app.dialogo.as_ref().unwrap().nota.is_some(), "no two layers with one name");
    // Move the first box to the new layer: one step, and the dialog closes.
    b.app.tocar_dialogo(Act::Boton(23));
    assert!(b.app.dialogo.is_none());
    assert!(slide(&mut b).contains("layer=\"Bocetos\""), "{}", slide(&mut b));
    b.pintar();
    let n = vd(&mut b).formas().len();
    // Hide it: the box is neither drawn nor chosen.
    b.app.hacer(cmd(DrawCmd::LayersDialog));
    b.app.tocar_dialogo(Act::Marcar(20));
    b.app.tocar_dialogo(Act::Aceptar);
    b.pintar();
    assert_eq!(vd(&mut b).formas().len(), n - 1);
    assert!(vd(&mut b).formas().iter().all(|f| f.id != r1));
    b.app.hacer(Accion::Todo);
    assert_eq!(vd(&mut b).sel, vec![r2]);
    // Undo shows it again.
    b.app.hacer(Accion::Deshacer);
    b.pintar();
    assert_eq!(vd(&mut b).formas().len(), n);
}

#[test]
fn dimension_line_tool() {
    let mut b = drawing();
    b.accion(cmd(DrawCmd::MeasureTool));
    assert!(vd(&mut b).herramienta().is_some());
    drag(&mut b, (100., 300.), (100. + 72. / 2.54 * 5., 300.));
    let s = slide(&mut b);
    assert!(s.contains("measure=\"1\"") && s.matches("type=\"triangle\"").count() == 2, "{s}");
    b.pintar();
    let mut f = dibujo::Fuentes::default();
    let p = vd(&mut b).pagina(0, &mut f).unwrap();
    assert!(p.ordenes.iter().any(|o| matches!(o, Orden::Texto { forma, .. } if &*forma.texto == "5,00 cm")));
    // One per pick, like the other tools; then the line tool draws plain lines again.
    assert!(vd(&mut b).herramienta().is_none());
    tool(&mut b, 1);
    drag(&mut b, (100., 400.), (300., 400.));
    assert_eq!(slide(&mut b).matches("measure=\"1\"").count(), 1);
}

#[test]
fn export_the_selection_cropped() {
    let mut b = drawing();
    let (r1, _) = two_boxes(&mut b);
    let d = std::env::temp_dir().join(format!("rustyoffice-draw-sel-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.pestanas[0].id;
    // Nothing chosen: says so and asks nothing.
    vd(&mut b).sel.clear();
    assert!(b.app.op_dibujo(OpD::Tool(DrawCmd::ExportSelection(false))).is_none());
    vd(&mut b).sel = vec![r1];
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.op_dibujo(OpD::Tool(DrawCmd::ExportSelection(false))) else { panic!("asks where") };
    assert!(nombre.ends_with("-seleccion.png"), "{nombre}");
    b.app.guardar_en(id, d.join("a.png"));
    let im = image::load_from_memory(&std::fs::read(d.join("a.png")).unwrap()).unwrap();
    // The first box is 150 x 100 points; 300 dpi with a small margin.
    let k = 300. / 72.;
    assert_eq!((im.width(), im.height()), (((150. + 12.) * k as f32).round() as u32, ((100. + 12.) * k as f32).round() as u32));
    b.app.op_dibujo(OpD::Tool(DrawCmd::ExportSelection(true)));
    b.app.guardar_en(id, d.join("a.svg"));
    let svg = std::fs::read_to_string(d.join("a.svg")).unwrap();
    assert!(svg.contains("width=\"162") || svg.contains("162pt") || svg.contains("viewBox=\"0 0 162"), "{}", &svg[..svg.len().min(300)]);
    // The page export after it is the whole page again.
    b.app.op_dibujo(OpD::Exportar(false));
    b.app.guardar_en(id, d.join("b.png"));
    assert_eq!(image::load_from_memory(&std::fs::read(d.join("b.png")).unwrap()).unwrap().width(), 1920);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn moving_snaps_to_other_shapes_with_guides() {
    let mut b = drawing();
    let (r1, r2) = two_boxes(&mut b);
    b.app.op_dibujo(OpD::Tool(DrawCmd::Snap));
    // Box 2 (500, 300) is dragged left so its left edge lands 2 points off box 1's (100).
    vd(&mut b).sel = vec![r2];
    let (a, z) = (screen(&mut b, (560., 350.)), screen(&mut b, (162., 392.)));
    b.app.mover(a.0, a.1);
    b.app.pulsar(a.0, a.1, Mods::default(), 1);
    for k in 1..=5 {
        let t = k as f32 / 5.;
        b.app.mover(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
    }
    assert!(vd(&mut b).dib.as_ref().unwrap().guides.iter().any(|g| g.0 && (g.1 - 100.).abs() < 0.01), "a vertical guide at x = 100");
    b.pintar();
    b.app.soltar(z.0, z.1);
    b.pintar();
    let c = vd(&mut b).forma(r2).unwrap().caja;
    assert!((c[0] - 100.).abs() < 0.01, "snapped: {c:?}");
    assert!((c[1] - 342.).abs() < 0.01, "nothing to snap to vertically: {c:?}");
    // Switched off, it stays where it is dropped.
    b.app.hacer(Accion::Deshacer);
    b.app.op_dibujo(OpD::Tool(DrawCmd::Snap));
    vd(&mut b).sel = vec![r2];
    drag(&mut b, (560., 350.), (162., 392.));
    let c = vd(&mut b).forma(r2).unwrap().caja;
    assert!((c[0] - 102.).abs() < 0.5, "{c:?}");
    let _ = r1;
}

#[test]
fn svg_files_come_in_as_editable_shapes() {
    let mut b = drawing();
    let r = std::env::temp_dir().join(format!("rustyoffice-draw-{}.svg", std::process::id()));
    std::fs::write(&r, br##"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="1000"><rect width="1000" height="1000" fill="#336699"/><circle cx="3500" cy="500" r="500" fill="none" stroke="red"/><text>t</text></svg>"##).unwrap();
    let id = b.app.pestanas[0].id;
    let Some(Orden2::Imagen(t)) = b.app.hacer(Accion::Imagen) else { panic!("asks for a file") };
    assert_eq!(t, id);
    b.app.evento(Evento::Imagen(id, r.clone()));
    std::fs::remove_file(&r).unwrap();
    b.pintar();
    let sel = vd(&mut b).sel.clone();
    assert_eq!(sel.len(), 2, "both shapes, chosen");
    let s = slide(&mut b);
    assert_eq!(s.matches("<a:custGeom>").count(), 2, "{s}");
    assert!(s.contains("336699") && s.contains("FF0000"));
    // Shrunk to fit the page, and centred.
    let (sw, sh) = vd(&mut b).medidas();
    let cajas: Vec<[f32; 4]> = sel.iter().map(|i| vd(&mut b).forma(*i).unwrap().caja).collect();
    let (x0, x1) = (cajas.iter().map(|c| c[0]).fold(f32::MAX, f32::min), cajas.iter().map(|c| c[0] + c[2]).fold(f32::MIN, f32::max));
    assert!((x1 - x0 - sw * 0.9).abs() < 1. && ((x0 + x1) / 2. - sw / 2.).abs() < 1., "{cajas:?} {sw}x{sh}");
    assert!(b.app.pestanas[0].nota.as_deref().is_some_and(|n| n.contains('1')), "one element skipped: {:?}", b.app.pestanas[0].nota);
    // One undo step.
    b.app.hacer(Accion::Deshacer);
    assert!(!slide(&mut b).contains("custGeom"));
}
