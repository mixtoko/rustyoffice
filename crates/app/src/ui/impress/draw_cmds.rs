//! RustyDraw commands added on top of the first toolbar: connector kinds, and the menus that the
//! other `draw_*` modules fill in. Each command is one undo step.
use super::*;
use presentation::edit::ConnectorKind;

/// Names of the connector kinds, in `ConnectorKind::ALL` order.
pub(super) const CONNECTORS: [&str; 3] = ["Conector estándar", "Conector recto", "Conector curvo"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum DrawCmd {
    ConnectorMenu,
    /// Kind of the new connectors, and of the chosen ones.
    Connector(u8),
    /// Shape gallery on a group.
    Gallery(u8),
    /// Shape `k` of a gallery group, for the shapes tool.
    Shape(u8, u8),
    /// Fill styles (`draw_page`).
    FillMenu,
    Fill(u8),
    /// Name, size and orientation of the page.
    PageDialog,
    /// Layers: shown, printed, locked; moving shapes to one.
    LayersDialog,
    /// The line tool, drawing a dimension line.
    MeasureTool,
    MeasureDialog,
    LineDialog,
    /// Name, title and description of a shape.
    NamesDialog,
    /// The chosen shapes in the opposite order.
    Reverse,
    /// The zoom that shows what is chosen.
    ZoomSelection,
    ImageDialog,
    AreaDialog,
    PictureFill,
    /// The chosen shapes as an image: PNG, or SVG if true.
    ExportSelection(bool),
    /// Shows the rulers, or not.
    Rulers,
}

pub(super) fn help(c: DrawCmd) -> &'static str {
    match c {
        DrawCmd::ConnectorMenu => "Tipo de conector: estándar, recto o curvo",
        DrawCmd::FillMenu => "Estilo de relleno: degradado, trama o transparencia",
        DrawCmd::Gallery(g) => draw_shapes::LIBRARY.get(g as usize).map_or("", |g| g.0),
        DrawCmd::Shape(g, k) => draw_shapes::entry(g, k).map_or("", |e| e.0),
        DrawCmd::MeasureTool => "Línea de cota: mide lo que va de un punto a otro",
        _ => "",
    }
}

pub(super) fn kind_of(k: u8) -> ConnectorKind {
    ConnectorKind::ALL[k as usize % ConnectorKind::ALL.len()]
}
fn index_of(kind: ConnectorKind) -> u8 {
    ConnectorKind::ALL.iter().position(|x| *x == kind).unwrap_or(0) as u8
}
fn cmd(c: DrawCmd) -> Action {
    Action::Impress(Op::Drawing(OpD::Tool(c)))
}
fn check(on: bool, s: &str) -> String {
    format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s))
}

/// Right-click entries for a connector: its kind.
pub(super) fn context_items(v: &mut SlidesView, id: u32) -> Vec<bar::Choice> {
    let i = v.current;
    let Some(kind) = v.editor.as_mut().and_then(|e| e.tipo_conector(i, id)) else { return vec![] };
    let mut o: Vec<bar::Choice> = ConnectorKind::ALL.iter().zip(CONNECTORS).map(|(k, n)| op(check(*k == kind, n), "", cmd(DrawCmd::Connector(index_of(*k))))).collect();
    o.push(rule());
    o
}

/// Right-click entries of the empty page: snapping to shapes and the rulers.
pub(in crate::ui) fn view_items(v: &SlidesView) -> Vec<bar::Choice> {
    let Some(d) = &v.drawing else { return vec![] };
    let mut o = draw_snap::items(v);
    o.push(op(check(!d.hide_rulers, "Reglas"), "", cmd(DrawCmd::Rulers)));
    o
}

/// Toolbar icon of the connector tool, in the kind that will be drawn.
pub(super) fn connector_icon(o: &mut Vec<Command>, kind: ConnectorKind, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32)| o.push(Command::Line { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: y + b.1, thickness: 1.3, color: c, dash: Dash::Solid });
    o.extend(render::frame(x - 8., y + 2., 6., 5., 1.3, c));
    o.extend(render::frame(x + 2., y - 7., 6., 5., 1.3, c));
    match kind {
        ConnectorKind::Standard => {
            l(o, (-5., 2.), (-5., -4.5));
            l(o, (-5., -4.5), (2., -4.5));
        }
        ConnectorKind::Straight => l(o, (-2., 2.), (2., -2.)),
        ConnectorKind::Curved => {
            let v: Vec<(f32, f32)> = (0..=8).map(|i| i as f32 / 8.).map(|t| (-5. + 7. * t * t, 2. - 6.5 * (2. * t - t * t))).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
    }
}

impl App {
    pub(super) fn draw_cmd(&mut self, c: DrawCmd) -> Option<WindowCommand> {
        let ids: Vec<u32> = self.selected().iter().map(|x| x.0).collect();
        match c {
            DrawCmd::ConnectorMenu => {
                let current = self.slides().and_then(|v| v.drawing.as_ref().map(|d| d.connector)).unwrap_or_default();
                let v = ConnectorKind::ALL.iter().zip(CONNECTORS).map(|(k, n)| op(check(*k == current, n), "", cmd(DrawCmd::Connector(index_of(*k))))).collect();
                self.menu_op(Op::Drawing(OpD::Tool(c)), v);
            }
            DrawCmd::Connector(k) => {
                let kind = kind_of(k);
                let v = self.slides()?;
                let i = v.current;
                let connectors = v.editor.as_mut().is_some_and(|e| ids.iter().any(|id| e.tipo_conector(i, *id).is_some()));
                if let Some(d) = v.drawing.as_mut() {
                    d.connector = kind;
                }
                if connectors {
                    self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_tipo_conector(v.current, &ids, kind));
                } else {
                    return self.drawing_op(OpD::Herr(TOOLS.iter().position(|h| *h == Herr::Connector).unwrap_or(0) as u8));
                }
            }
            DrawCmd::Gallery(cat) => self.open_shape_gallery(cat),
            DrawCmd::Shape(cat, k) => {
                let e = draw_shapes::entry(cat, k)?;
                self.drawing_op(OpD::Herr(TOOLS.iter().position(|h| *h == Herr::Shape).unwrap_or(0) as u8));
                let d = self.slides()?.drawing.as_mut()?;
                d.forma_lib = Some(e);
                d.locked = false;
                d.grupo_formas = cat;
            }
            DrawCmd::FillMenu => self.fill_menu(),
            DrawCmd::Fill(k) => self.set_fill(k, ids),
            DrawCmd::PageDialog => self.open_page_dialog(),
            DrawCmd::LayersDialog => self.open_layers_dialog(),
            DrawCmd::ExportSelection(svg) => return self.ask_export_selection(svg),
            DrawCmd::Rulers => {
                let v = self.slides()?;
                match v.drawing.as_mut() {
                    Some(d) => d.hide_rulers = !d.hide_rulers,
                    None => v.extra.rulers = !v.extra.rulers,
                }
            }
            DrawCmd::ImageDialog => self.open_image_dialog(false),
            DrawCmd::NamesDialog => self.open_names_dialog(),
            DrawCmd::Reverse => {
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.reverse_order(v.current, &ids));
            }
            DrawCmd::ZoomSelection => {
                let v = self.slides()?;
                let b = v.sel.iter().filter_map(|id| v.shape(*id)).map(draw_export::extent).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
                v.zoom_to(b);
            }
            DrawCmd::LineDialog => self.open_line_dialog(),
            DrawCmd::MeasureDialog => self.open_measure_dialog(),
            DrawCmd::AreaDialog => self.open_area_dialog(),
            DrawCmd::PictureFill => return self.ask_picture_fill(),
            DrawCmd::MeasureTool => {
                self.drawing_op(OpD::Herr(TOOLS.iter().position(|h| *h == Herr::Line).unwrap_or(0) as u8));
                self.slides()?.drawing.as_mut()?.measure = true;
            }
        }
        None
    }
}

/// Toolbar icon of the dimension line tool: a line with arrows and a tick at each end.
pub(super) fn measure_icon(o: &mut Vec<Command>, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32)| o.push(Command::Line { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: b.1 + y, thickness: 1.2, color: c, dash: Dash::Solid });
    l(o, (-7., -5.), (-7., 5.));
    l(o, (7., -5.), (7., 5.));
    l(o, (-6., 0.), (6., 0.));
    for s in [-1f32, 1.] {
        l(o, (6. * s, 0.), (3.5 * s, -2.5));
        l(o, (6. * s, 0.), (3.5 * s, 2.5));
    }
}

/// Points of an elbow or curved connector as drawn, in slide points.
pub(in crate::ui) fn connector_path(f: &ShapeView) -> Option<Vec<(f32, f32)>> {
    let prst = f.connector_preset.as_deref()?;
    let [x, y, w, h] = f.bbox;
    let v = render::geometry::preset(prst, &|_| None, w, h)?;
    let (fh, fv) = f.flip;
    let pts = v.into_iter().flat_map(|t| t.contours).flat_map(|c| c.0).map(|(px, py)| {
        let q = (x + if fh { w - px } else { px }, y + if fv { h - py } else { py });
        if f.rotation != 0. {
            paint::rotate(q, f, f.rotation)
        } else {
            q
        }
    });
    Some(pts.collect())
}

/// Distance from `p` to an elbow or curved connector; `None` for other shapes.
pub(in crate::ui) fn connector_distance(f: &ShapeView, p: (f32, f32)) -> Option<f32> {
    let v = connector_path(f)?;
    let secs = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0. { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0., 1.) } else { 0. };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    v.windows(2).map(|w| secs(w[0], w[1])).reduce(f32::min)
}
