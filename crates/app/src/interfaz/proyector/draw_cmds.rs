//! RustyDraw commands added on top of the first toolbar: connector kinds, and the menus that the
//! other `draw_*` modules fill in. Each command is one undo step.
use super::*;
use presentacion::edicion::ConnectorKind;

/// Names of the connector kinds, in `ConnectorKind::ALL` order.
pub(super) const CONNECTORS: [&str; 3] = ["Conector estándar", "Conector recto", "Conector curvo"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::interfaz) enum DrawCmd {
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
    /// The chosen shapes as an image: PNG, or SVG if true.
    ExportSelection(bool),
    /// Switches: snap to other shapes, rulers.
    Snap,
    Rulers,
}

pub(super) fn help(c: DrawCmd) -> &'static str {
    match c {
        DrawCmd::ConnectorMenu => "Tipo de conector: estándar, recto o curvo",
        DrawCmd::FillMenu => "Estilo de relleno: degradado, trama o transparencia",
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
fn cmd(c: DrawCmd) -> Accion {
    Accion::Proyector(Op::Dibujo(OpD::Tool(c)))
}
fn check(on: bool, s: &str) -> String {
    format!("{}{}", if on { "✓ " } else { "     " }, crate::idioma::tr(s))
}

/// Right-click entries for a connector: its kind.
pub(super) fn context_items(v: &mut VistaLaminas, id: u32) -> Vec<barra::Opcion> {
    let i = v.actual;
    let Some(kind) = v.editor.as_mut().and_then(|e| e.tipo_conector(i, id)) else { return vec![] };
    let mut o: Vec<barra::Opcion> = ConnectorKind::ALL.iter().zip(CONNECTORS).map(|(k, n)| op(check(*k == kind, n), "", cmd(DrawCmd::Connector(index_of(*k))))).collect();
    o.push(raya());
    o
}

/// Right-click entries of the empty page: snapping to shapes and the rulers.
pub(super) fn view_items(v: &VistaLaminas) -> Vec<barra::Opcion> {
    let Some(d) = &v.dib else { return vec![] };
    vec![op(check(d.snap, "Ajustar a las formas"), "", cmd(DrawCmd::Snap)), op(check(!d.hide_rulers, "Reglas"), "", cmd(DrawCmd::Rulers))]
}

/// Toolbar icon of the connector tool, in the kind that will be drawn.
pub(super) fn connector_icon(o: &mut Vec<Orden>, kind: ConnectorKind, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32)| o.push(Orden::Linea { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: y + b.1, grosor: 1.3, color: c, patron: Patron::Continuo });
    o.extend(dibujo::marco(x - 8., y + 2., 6., 5., 1.3, c));
    o.extend(dibujo::marco(x + 2., y - 7., 6., 5., 1.3, c));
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
    pub(super) fn draw_cmd(&mut self, c: DrawCmd) -> Option<Orden2> {
        let ids: Vec<u32> = self.elegidas().iter().map(|x| x.0).collect();
        match c {
            DrawCmd::ConnectorMenu => {
                let actual = self.laminas().and_then(|v| v.dib.as_ref().map(|d| d.conector)).unwrap_or_default();
                let v = ConnectorKind::ALL.iter().zip(CONNECTORS).map(|(k, n)| op(check(*k == actual, n), "", cmd(DrawCmd::Connector(index_of(*k))))).collect();
                self.menu_op(Op::Dibujo(OpD::Tool(c)), v);
            }
            DrawCmd::Connector(k) => {
                let kind = kind_of(k);
                let v = self.laminas()?;
                let i = v.actual;
                let connectors = v.editor.as_mut().is_some_and(|e| ids.iter().any(|id| e.tipo_conector(i, *id).is_some()));
                if let Some(d) = v.dib.as_mut() {
                    d.conector = kind;
                }
                if connectors {
                    self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_tipo_conector(v.actual, &ids, kind));
                } else {
                    return self.op_dibujo(OpD::Herr(HERRAMIENTAS.iter().position(|h| *h == Herr::Conector).unwrap_or(0) as u8));
                }
            }
            DrawCmd::Gallery(cat) => self.open_shape_gallery(cat),
            DrawCmd::Shape(cat, k) => {
                let e = draw_shapes::entry(cat, k)?;
                self.op_dibujo(OpD::Herr(HERRAMIENTAS.iter().position(|h| *h == Herr::Forma).unwrap_or(0) as u8));
                let d = self.laminas()?.dib.as_mut()?;
                d.forma_lib = Some(e);
                d.grupo_formas = cat;
            }
            DrawCmd::FillMenu => self.fill_menu(),
            DrawCmd::Fill(k) => self.set_fill(k, ids),
            DrawCmd::PageDialog => self.open_page_dialog(),
            DrawCmd::LayersDialog => self.open_layers_dialog(),
            DrawCmd::ExportSelection(svg) => return self.ask_export_selection(svg),
            DrawCmd::Snap | DrawCmd::Rulers => {
                let d = self.laminas()?.dib.as_mut()?;
                if c == DrawCmd::Snap {
                    d.snap = !d.snap;
                } else {
                    d.hide_rulers = !d.hide_rulers;
                }
            }
            DrawCmd::MeasureTool => {
                self.op_dibujo(OpD::Herr(HERRAMIENTAS.iter().position(|h| *h == Herr::Linea).unwrap_or(0) as u8));
                self.laminas()?.dib.as_mut()?.measure = true;
            }
        }
        None
    }
}

/// Toolbar icon of the dimension line tool: a line with arrows and a tick at each end.
pub(super) fn measure_icon(o: &mut Vec<Orden>, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32)| o.push(Orden::Linea { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: b.1 + y, grosor: 1.2, color: c, patron: Patron::Continuo });
    l(o, (-7., -5.), (-7., 5.));
    l(o, (7., -5.), (7., 5.));
    l(o, (-6., 0.), (6., 0.));
    for s in [-1f32, 1.] {
        l(o, (6. * s, 0.), (3.5 * s, -2.5));
        l(o, (6. * s, 0.), (3.5 * s, 2.5));
    }
}

/// Points of an elbow or curved connector as drawn, in slide points.
pub(in crate::interfaz) fn connector_path(f: &FormaVista) -> Option<Vec<(f32, f32)>> {
    let prst = f.connector_preset.as_deref()?;
    let [x, y, w, h] = f.caja;
    let v = dibujo::geometria::prefijada(prst, &|_| None, w, h)?;
    let (fh, fv) = f.volteo;
    let pts = v.into_iter().flat_map(|t| t.contornos).flat_map(|c| c.0).map(|(px, py)| {
        let q = (x + if fh { w - px } else { px }, y + if fv { h - py } else { py });
        if f.giro != 0. {
            pintar::girar(q, f, f.giro)
        } else {
            q
        }
    });
    Some(pts.collect())
}

/// Distance from `p` to an elbow or curved connector; `None` for other shapes.
pub(in crate::interfaz) fn connector_distance(f: &FormaVista, p: (f32, f32)) -> Option<f32> {
    let v = connector_path(f)?;
    let seg = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0. { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0., 1.) } else { 0. };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    v.windows(2).map(|w| seg(w[0], w[1])).reduce(f32::min)
}
