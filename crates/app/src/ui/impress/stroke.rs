//! RustyDraw: the slide editor as a drawing program. Tools for lines, arrows, connectors,
//! freehand lines, shapes and text; line style, flips, alignment and snap to grid. Zoom,
//! rotation and groups are the editor's own (`more`), shared with RustyImpress. A drawing is a presentation-like document whose pages are slides without
//! placeholders, so pages, undo, saving and printing are the ones RustyImpress has.
use ooxml::light_sort::LightSort as _;
use super::*;
use render::Dash;
use presentation::edit::{Union, DASHES, FIXED};

/// Grid step: half a centimetre, in points.
pub(in crate::ui) const GRID: f32 = 72. / 2.54 * 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::ui) enum Herr {
    #[default]
    Choose,
    Line,
    Arrow,
    Connector,
    Freehand,
    Rect,
    Ellipse,
    Shape,
    Text,
}
const TOOLS: [Herr; 9] = [Herr::Choose, Herr::Line, Herr::Arrow, Herr::Connector, Herr::Freehand, Herr::Rect, Herr::Ellipse, Herr::Shape, Herr::Text];

/// Line widths of the menu, in points.
const WIDTHS: [f32; 7] = [0.5, 1., 1.5, 2., 3., 4.5, 6.];
/// Line ends of the menu: name, start and end.
const ENDS: [(&str, &str, &str); 8] = [
    ("Sin puntas", "none", "none"),
    ("Flecha al final", "none", "triangle"),
    ("Flecha al principio", "triangle", "none"),
    ("Flechas en los dos extremos", "triangle", "triangle"),
    ("Flecha abierta al final", "none", "arrow"),
    ("Flecha fina al final", "none", "stealth"),
    ("Círculo al final", "none", "oval"),
    ("Rombo al final", "none", "diamond"),
];
const ALIGNMENTS: [&str; 6] = ["Izquierda", "Centro", "Derecha", "Arriba", "Medio", "Abajo"];

/// Drawing orders.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OpD {
    New,
    Herr(u8),
    ShapesMenu,
    WidthMenu,
    Width(u8),
    DashMenu,
    DashStyle(u8),
    ArrowheadsMenu,
    Arrowheads(u8),
    Flip(bool),
    AlignMenu,
    Align(u8),
    Distribute(bool),
    Grid,
    NewPage,
    Export(bool),
    /// Commands of `draw_cmds`.
    Tool(draw_cmds::DrawCmd),
}
/// The end of the bar of drawings: format of the text.
const TAIL: [Action; 7] = [Action::Letters(letters::Op::Menu), Action::HAlign(0), Action::HAlign(1), Action::HAlign(2), Action::HAlign(3), Action::ListText(false), Action::ListText(true)];
/// Name in the "»" menu of the buttons whose help says more than that.
pub(super) fn hidden_name(d: OpD) -> Option<&'static str> {
    Some(match d {
        OpD::AlignMenu => "Alinear",
        OpD::ArrowheadsMenu => "Puntas",
        OpD::Grid => "Ajustar a la rejilla",
        _ => return None,
    })
}
pub(super) fn help(d: OpD) -> &'static str {
    match d {
        OpD::Herr(k) => match TOOLS.get(k as usize) {
            Some(Herr::Choose) => "Elegir y mover (Esc)",
            Some(Herr::Line) => "Línea",
            Some(Herr::Arrow) => "Flecha",
            Some(Herr::Connector) => "Conector: une dos formas y las sigue al moverlas",
            Some(Herr::Freehand) => "Línea a mano alzada",
            Some(Herr::Rect) => "Rectángulo",
            Some(Herr::Ellipse) => "Elipse",
            Some(Herr::Shape) => "Forma",
            Some(Herr::Text) => "Cuadro de texto",
            _ => "",
        },
        OpD::ShapesMenu => "Formas básicas",
        OpD::WidthMenu => "Grosor de la línea",
        OpD::DashMenu => "Estilo de la línea",
        OpD::ArrowheadsMenu => "Puntas de flecha",
        OpD::AlignMenu => "Alinear y distribuir",
        OpD::Grid => "Ajustar a la rejilla (y los giros, de 15 en 15 grados)",
        OpD::Tool(c) => draw_cmds::help(c),
        _ => "",
    }
}

/// Drawing state of a view.
#[derive(Default, Debug)]
pub(in crate::ui) struct Drawing {
    pub herr: Herr,
    /// Kind of the new connectors.
    pub connector: presentation::edit::ConnectorKind,
    /// Shape of the library (`draw_shapes`) for the shapes tool, instead of `shape`.
    pub forma_lib: Option<(&'static str, &'static str)>,
    /// Group of the library shown last.
    pub grupo_formas: u8,
    /// The line tool draws dimension lines.
    pub measure: bool,
    /// The tool was taken with a double click: it serves for more than one shape.
    pub locked: bool,
    /// Shapes waiting for the save dialog to be exported as an image.
    pub export_sel: Vec<u32>,
    pub hide_rulers: bool,
}

/// File menu of a drawing, after the new and open entries.
pub(in crate::ui) fn drawing_file_menu() -> Vec<bar::Choice> {
    let od = |d: OpD| Action::Impress(Op::Drawing(d));
    vec![
        rule(),
        op("Guardar", "Ctrl+S", Action::Save),
        op("Guardar como…", "Ctrl+Mayús+S", Action::SaveAs),
        op("Exportar a PDF…", "", Action::ExportPdf),
        draw_image::entry(),
        op("Exportar la página como PNG…", "", od(OpD::Export(false))),
        op("Exportar la página como SVG…", "", od(OpD::Export(true))),
        op("Exportar la selección como PNG…", "", od(OpD::Tool(draw_cmds::DrawCmd::ExportSelection(false)))),
        op("Exportar la selección como SVG…", "", od(OpD::Tool(draw_cmds::DrawCmd::ExportSelection(true)))),
        op("Página…", "", od(OpD::Tool(draw_cmds::DrawCmd::PageDialog))),
        op("Fondo…", "", Action::Impress(Op::Master(super::OpP::BackgroundMenu))),
        op("Capas…", "", od(OpD::Tool(draw_cmds::DrawCmd::LayersDialog))),
        op("Imprimir…", "Ctrl+P", Action::Print),
    ]
}
/// Whether a file is an OpenDocument drawing (by its content, or a flat one by its root).
pub(super) fn is_drawing(path: &Path) -> bool {
    !path.as_os_str().is_empty() && (crate::formats::odf(path) == Some(odf::Kind::Drawing) || crate::formats::pdf(path))
}

/// A connection site of a shape as drawn: 0 top, 1 left, 2 bottom, 3 right.
pub(in crate::ui) fn shape_pos(f: &ShapeView, k: u8) -> (f32, f32) {
    let [x, y, w, h] = f.bbox;
    let (cx, cy) = (x + w / 2., y + h / 2.);
    // From 4 on, its own glue points.
    let own = (k / 4).checked_sub(1).and_then(|k| f.glue.get(k as usize));
    let q = |b: bool, v: f32| if b { 1. - v } else { v };
    let p = match k % 4 {
        _ if own.is_some() => own.map_or((cx, cy), |p| (x + w * q(f.flip.0, p.0), y + h * q(f.flip.1, p.1))),
        0 => (cx, y),
        1 => (x, cy),
        2 => (cx, y + h),
        _ => (x + w, cy),
    };
    if f.rotation != 0. {
        paint::rotate(p, f, f.rotation)
    } else {
        p
    }
}
/// Every connection site of a shape: its sides and its own points.
fn sites(f: &ShapeView) -> impl Iterator<Item = u8> + '_ {
    (0..4).chain(f.glue.iter().enumerate().map(|(k, p)| presentation::edit::glue_site(k, *p, f.flip)))
}
fn nearest_site(f: &ShapeView, p: (f32, f32)) -> u8 {
    sites(f).min_by(|a, b| {
        let d = |k| {
            let q = shape_pos(f, k);
            (q.0 - p.0).hypot(q.1 - p.1)
        };
        d(*a).total_cmp(&d(*b))
    }).unwrap_or(0)
}
/// Ends of a line as drawn: its flips say which corner is the start.
pub(in crate::ui) fn ends(f: &ShapeView) -> [(f32, f32); 2] {
    let [x, y, w, h] = f.bbox;
    let (fh, fv) = f.flip;
    let a = (if fh { x + w } else { x }, if fv { y + h } else { y });
    let b = (if fh { x } else { x + w }, if fv { y } else { y + h });
    [a, b].map(|p| if f.rotation != 0. { paint::rotate(p, f, f.rotation) } else { p })
}

/// New boxes to align (`mode` 0..6 as in `ALIGNMENTS`) shapes: one with another, or with the page. One alone, with the page.
pub(in crate::ui) fn align(bboxes: &[(u32, [f32; 4])], mode: u8, page: (f32, f32), to_page: bool) -> Vec<(u32, [f32; 4])> {
    if bboxes.is_empty() {
        return vec![];
    }
    let (x0, y0, x1, y1) = if to_page || bboxes.len() == 1 {
        (0., 0., page.0, page.1)
    } else {
        bboxes.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, (_, c)| (m.0.min(c[0]), m.1.min(c[1]), m.2.max(c[0] + c[2]), m.3.max(c[1] + c[3])))
    };
    bboxes
        .iter()
        .map(|(id, c)| {
            let mut n = *c;
            match mode {
                0 => n[0] = x0,
                1 => n[0] = (x0 + x1 - c[2]) / 2.,
                2 => n[0] = x1 - c[2],
                3 => n[1] = y0,
                4 => n[1] = (y0 + y1 - c[3]) / 2.,
                _ => n[1] = y1 - c[3],
            }
            (*id, n)
        })
        .collect()
}
/// Equal gaps between shapes, keeping the first and the last where they are; in a page of that size, also between them and its sides.
pub(in crate::ui) fn distribute(bboxes: &[(u32, [f32; 4])], horizontal: bool, page: Option<(f32, f32)>) -> Vec<(u32, [f32; 4])> {
    if bboxes.len() < if page.is_some() { 1 } else { 3 } {
        return vec![];
    }
    let (a, l) = if horizontal { (0, 2) } else { (1, 3) };
    let mut v = bboxes.to_vec();
    v.light_sort_by(|p, q| (p.1[a] + p.1[l] / 2.).total_cmp(&(q.1[a] + q.1[l] / 2.)));
    let (begin, end) = match page {
        Some(p) => (0., if horizontal { p.0 } else { p.1 }),
        None => (v[0].1[a], v[v.len() - 1].1[a] + v[v.len() - 1].1[l]),
    };
    let busy: f32 = v.iter().map(|c| c.1[l]).sum();
    let gaps = if page.is_some() { v.len() + 1 } else { v.len() - 1 };
    let stub = (end - begin - busy) / gaps as f32;
    let mut pos = begin + if page.is_some() { stub } else { 0. };
    for c in &mut v {
        c.1[a] = pos;
        pos += c.1[l] + stub;
    }
    v
}
pub(super) fn round(v: f32) -> f32 {
    let g = units::grid_step();
    (v / g).round() * g
}

impl SlidesView {
    pub(in crate::ui) fn set_drawing(&mut self, d: Option<Box<Drawing>>) {
        self.without_notes |= d.is_some();
        self.drawing = d;
    }
    pub(in crate::ui) fn is_drawing(&self) -> bool {
        self.drawing.is_some()
    }
    /// The drawing tool in use, if it is not the selection one.
    pub(super) fn tool(&self) -> Option<Herr> {
        // A motion path is drawn like any freehand line.
        self.extra.path.map(|_| Herr::Freehand).or(self.extra.pens.marker.map(|_| Herr::Freehand)).or(self.extra.place.map(|s| s.tool())).or(self.drawing.as_ref().map(|d| d.herr).filter(|h| *h != Herr::Choose))
    }
    /// Where Enter puts what the tool in the hand draws, so that it is in the middle of the page.
    /// One that stays is for the mouse.
    pub(super) fn middle(&self) -> Option<(f32, f32)> {
        let free = matches!(self.gesture, Gesture::Nothing) && self.extra.place != Some(place_shape::Shape::Mark) && self.drawing.as_ref().is_none_or(|d| !d.locked);
        let (w, h) = match self.tool().filter(|_| free)? {
            Herr::Choose | Herr::Freehand => return None,
            Herr::Line | Herr::Arrow | Herr::Connector => (100., 0.),
            Herr::Text => (200., 30.),
            _ => (100., 70.),
        };
        let page = self.sizes();
        Some(((page.0 - w) / 2., (page.1 - h) / 2.))
    }
    pub(super) fn grid(&self) -> bool {
        self.extra.snaps.grid
    }
    pub(super) fn snap(&self, p: (f32, f32)) -> (f32, f32) {
        (self.snap_axis(true, p.0), self.snap_axis(false, p.1))
    }
    /// Move that leaves the top-left corner of `bbox` on the grid.
    pub(super) fn snap_delta(&self, bbox: Option<[f32; 4]>, d: (f32, f32)) -> (f32, f32) {
        match bbox.filter(|_| self.grid()) {
            Some(c) => (round(c[0] + d.0) - c[0], round(c[1] + d.1) - c[1]),
            None => d,
        }
    }
    /// The edges a handle moves, on the guides or the grid.
    pub(super) fn snap_box(&self, c: [f32; 4], handle: u8) -> [f32; 4] {
        let (mut x0, mut y0, mut x1, mut y1) = (c[0], c[1], c[0] + c[2], c[1] + c[3]);
        if matches!(handle, 0 | 6 | 7) {
            x0 = self.snap_edge(true, x0);
        }
        if matches!(handle, 2..=4) {
            x1 = self.snap_edge(true, x1);
        }
        if matches!(handle, 0..=2) {
            y0 = self.snap_edge(false, y0);
        }
        if matches!(handle, 4..=6) {
            y1 = self.snap_edge(false, y1);
        }
        [x0, y0, (x1 - x0).max(1.), (y1 - y0).max(1.)]
    }
    /// Line ends of the selected line, on the screen.
    pub(in crate::ui) fn screen_endpoints(&self, f: &ShapeView) -> [(f32, f32); 2] {
        let s = self.position;
        ends(f).map(|p| (s.ox + p.0 * s.k, s.oy + p.1 * s.k))
    }
    /// What starts a drag at a screen point: a line end.
    pub(super) fn grip_at(&self, x: f32, y: f32) -> Option<Gesture> {
        if self.sel.len() != 1 || self.text.is_some() {
            return None;
        }
        let f = self.shape(self.sel[0]).filter(|f| f.line && !f.lock.any())?;
        let e = self.screen_endpoints(f);
        let k = e.iter().position(|p| (p.0 - x).abs() <= 6. && (p.1 - y).abs() <= 6.)?;
        let end = ends(f);
        Some(Gesture::Endpoint { id: f.id, k: k as u8, other: end[1 - k], point: end[k] })
    }
    /// Shape under a point other than `except`, to glue a connector end to.
    fn shape_to_connect(&self, p: (f32, f32), except: Option<u32>) -> Option<&ShapeView> {
        let tol = 6. / self.position.k.max(0.01);
        self.shapes().iter().rev().filter(|f| Some(f.id) != except && !f.line).find(|f| {
            let q = if f.rotation != 0. { paint::rotate(p, f, -f.rotation) } else { p };
            let [x, y, w, h] = f.bbox;
            q.0 >= x - tol && q.0 <= x + w + tol && q.1 >= y - tol && q.1 <= y + h + tol
        })
    }
    pub(super) fn union_at(&self, p: (f32, f32), except: Option<u32>) -> Option<(Union, (f32, f32))> {
        let f = self.shape_to_connect(p, except)?;
        let k = nearest_site(f, p);
        Some((Union { shape: f.id, position: k }, shape_pos(f, k)))
    }
    /// An end dropped somewhere on a shape goes to the side that suits it; one dropped on the very
    /// point stays there when the shapes move, as the branches of an organization chart need.
    fn as_dropped(&self, joins: &mut [Option<Union>; 2], end: usize, at: (f32, f32), site: (f32, f32)) {
        let near = (at.0 - site.0).hypot(at.1 - site.1) * self.position.k <= 10.;
        if near {
            joins[end] = joins[end].map(|u| if u.position < 4 { Union { position: u.position + FIXED, ..u } } else { u });
        } else if let [Some(a), Some(b)] = *joins {
            if a.position % 4 == b.position % 4 && joins[end].is_some_and(|u| u.position < 4) {
                joins[end] = joins[end].map(|u| Union { position: (u.position + 2) % 4, ..u });
            }
        }
    }
    /// Marks of the drawing tools: grid and what is being drawn.
    pub(super) fn drawing_layer(&self, o: &mut Vec<Command>, t: &Theme) {
        self.path_layer(o, t);
        self.grid_layer(o);
        if self.extra.pens.marker.is_some() {
            return self.pen_layer(o);
        }
        let Some(herr) = self.extra.place.map(|s| s.tool()).or(self.drawing.as_ref().map(|d| d.herr)) else { return };
        let s = self.position;
        let p = |q: (f32, f32)| (s.ox + q.0 * s.k, s.oy + q.1 * s.k);
        let line = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), dash| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.2, color: t.accent, dash });
        let point = |o: &mut Vec<Command>, q: (f32, f32)| {
            o.push(Command::Rect { x: q.0 - 4., y: q.1 - 4., w: 8., h: 8., color: t.accent });
            o.push(Command::Rect { x: q.0 - 2.5, y: q.1 - 2.5, w: 5., h: 5., color: 0xFFFFFF });
        };
        let positions = |o: &mut Vec<Command>, f: &ShapeView| {
            for k in sites(f) {
                let q = p(shape_pos(f, k));
                o.push(Command::Rect { x: q.0 - 3., y: q.1 - 3., w: 6., h: 6., color: 0xD9622B });
            }
        };
        // The own points of the shape chosen, or of all with the connector tool.
        for f in self.shapes().iter().filter(|f| !f.glue.is_empty() && (self.sel == [f.id] || herr == Herr::Connector)) {
            for (x, y) in sites(f).skip(4).map(|k| p(shape_pos(f, k))) {
                line(o, (x - 3.5, y - 3.5), (x + 3.5, y + 3.5), Dash::Solid);
                line(o, (x - 3.5, y + 3.5), (x + 3.5, y - 3.5), Dash::Solid);
            }
        }
        match &self.gesture {
            Gesture::Create { from, until } => {
                let (from, until) = &self.created(*from, *until);
                let (a, b) = (p(*from), p(*until));
                match herr {
                    Herr::Line | Herr::Arrow | Herr::Connector => {
                        if herr == Herr::Connector {
                            for q in [*from, *until] {
                                if let Some(f) = self.shape_to_connect(q, None) {
                                    positions(o, f);
                                }
                            }
                        }
                        line(o, a, b, Dash::Solid);
                    }
                    Herr::Ellipse => {
                        let (cx, cy, rx, ry) = ((a.0 + b.0) / 2., (a.1 + b.1) / 2., (b.0 - a.0).abs() / 2., (b.1 - a.1).abs() / 2.);
                        let v: Vec<(f32, f32)> = (0..=48).map(|i| i as f32 / 48. * std::f32::consts::TAU).map(|t| (cx + rx * t.cos(), cy + ry * t.sin())).collect();
                        for w in v.windows(2) {
                            line(o, w[0], w[1], Dash::Solid);
                        }
                    }
                    _ => {
                        let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                        o.push(Command::Overlay { x, y, w, h, color: t.accent, alpha: 0.08 });
                        let dash = if herr == Herr::Text { Dash::Dashed } else { Dash::Solid };
                        for (u, v) in [((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x + w, y + h), (x, y + h)), ((x, y + h), (x, y))] {
                            line(o, u, v, dash);
                        }
                    }
                }
            }
            Gesture::Freehand { points } => {
                for w in points.windows(2) {
                    line(o, p(w[0]), p(w[1]), Dash::Solid);
                }
            }
            Gesture::Endpoint { id, other, point: q, .. } => {
                if let Some(f) = self.shape_to_connect(*q, Some(*id)) {
                    positions(o, f);
                }
                line(o, p(*other), p(*q), Dash::Dashed);
                point(o, p(*q));
            }
            _ => {}
        }
    }
}

/// What `drawing_bar` has, in its order: a test says if they differ.
pub(super) fn bar_buttons() -> Vec<Option<Action>> {
    let od = |d: OpD| Action::Impress(Op::Drawing(d));
    let mut v = vec![Some(Action::Undo), Some(Action::Redo), None];
    for (i, h) in TOOLS.iter().enumerate() {
        v.push(Some(od(OpD::Herr(i as u8))));
        match h {
            Herr::Connector => v.push(Some(od(OpD::Tool(draw_cmds::DrawCmd::ConnectorMenu)))),
            Herr::Arrow => v.push(Some(od(OpD::Tool(draw_cmds::DrawCmd::MeasureTool)))),
            _ => {}
        }
    }
    let groups: [&[Action]; 5] = [
        &[od(OpD::ShapesMenu), curve_edit::curve(curve_edit::CurveCmd::Menu), Action::Image],
        &[Action::MenuColor(true), od(OpD::Tool(draw_cmds::DrawCmd::FillMenu)), Action::Impress(Op::OutlineMenu), od(OpD::WidthMenu), od(OpD::DashMenu), Action::Letters(letters::Op::Brush)],
        &[Action::Impress(Op::ArrangeMenu), od(OpD::AlignMenu)],
        &[od(OpD::Grid)],
        &[Action::Bold, Action::Italic, Action::Underline, Action::MenuColor(false), Action::FontsMenu, Action::MenuSize, od(OpD::ArrowheadsMenu)],
    ];
    v.extend(groups.map(|g| g.iter().copied().map(Some).collect::<Vec<_>>()).join(&None));
    v.extend(TAIL.map(Some));
    v
}

impl App {
    /// Adds a glue point to the chosen shape where the menu was opened, or removes them all.
    pub(super) fn glue_points(&mut self, add: bool) {
        let ids = self.affected();
        let (x, y) = self.menu_pos;
        self.with_slides(|v, _| {
            let at = v.to_slide(x, y);
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if !add {
                return e.clear_glue_points(v.current, &ids);
            }
            e.add_glue_point(v.current, *ids.first().ok_or("Elige antes una forma")?, at)
        });
    }
    pub fn new_drawing(&mut self) {
        self.new_drawing_with(Editor::blank_drawing());
    }
    pub(super) fn new_drawing_with(&mut self, e: Editor) {
        let n = (1..).find(|n| !self.tabs.iter().any(|p| p.title == trf!("Dibujo {}", n))).unwrap_or(1);
        let mut v = SlidesView::fresh(e);
        v.set_drawing(Some(Box::default()));
        self.add_tab(trf!("Dibujo {}", n), View::Slides(Box::new(v)));
    }
    pub(in crate::ui) fn is_current_drawing(&mut self) -> bool {
        self.slides().is_some_and(|v| v.is_drawing())
    }
    /// Shapes the order applies to, with their boxes as drawn.
    fn selected(&mut self) -> Vec<(u32, [f32; 4])> {
        let Some(v) = self.slides() else { return vec![] };
        let ids: Vec<u32> = match &v.text {
            Some(t) => vec![t.shape],
            None => v.sel.clone(),
        };
        ids.iter().filter_map(|id| v.shape(*id).map(|f| (*id, f.bbox))).collect()
    }
    pub(super) fn drawing_op(&mut self, d: OpD) -> Option<WindowCommand> {
        let ids: Vec<u32> = self.selected().iter().map(|x| x.0).collect();
        let list = |v: Vec<(String, Action)>| v.into_iter().map(|(n, a)| op(n, "", a)).collect::<Vec<_>>();
        let od = |d: OpD| Action::Impress(Op::Drawing(d));
        match d {
            OpD::New => self.new_drawing(),
            OpD::Herr(k) => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                let v = self.slides()?;
                v.leave_text();
                v.extra.pens.marker = None;
                let drawing = v.drawing.as_mut()?;
                drawing.herr = TOOLS.get(k as usize).copied().unwrap_or_default();
                drawing.measure = false;
                drawing.locked = false;
                v.extra.curves = Default::default();
            }
            OpD::ShapesMenu => {
                let group = self.slides().and_then(|v| v.drawing.as_ref().map(|d| d.grupo_formas)).unwrap_or(0);
                self.open_shape_gallery(group);
            }
            OpD::WidthMenu => {
                let mut v = list(WIDTHS.iter().enumerate().map(|(k, g)| (format!("{} pt", crate::regional::decimal(g.to_string())), od(OpD::Width(k as u8)))).collect());
                v.extend([rule(), op("Línea…", "", od(OpD::Tool(draw_cmds::DrawCmd::LineDialog)))]);
                self.menu_op(Op::Drawing(d), v);
            }
            OpD::Width(k) => {
                let g = WIDTHS[k as usize % WIDTHS.len()];
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_line(v.current, &ids, Some(g), None));
            }
            OpD::DashMenu => {
                let mut v = list(DASHES.iter().enumerate().map(|(k, g)| (g.0.to_string(), od(OpD::DashStyle(k as u8)))).collect());
                v.extend([rule(), op("Línea…", "", od(OpD::Tool(draw_cmds::DrawCmd::LineDialog)))]);
                self.menu_op(Op::Drawing(d), v);
            }
            OpD::DashStyle(k) => {
                let g = DASHES[k as usize % DASHES.len()].1;
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_line(v.current, &ids, None, Some(g)));
            }
            OpD::ArrowheadsMenu => {
                let mut v = list(ENDS.iter().enumerate().map(|(k, g)| (g.0.to_string(), od(OpD::Arrowheads(k as u8)))).collect());
                v.extend([rule(), op("Línea…", "", od(OpD::Tool(draw_cmds::DrawCmd::LineDialog)))]);
                self.menu_op(Op::Drawing(d), v);
            }
            OpD::Arrowheads(k) => {
                let (_, a, b) = ENDS[k as usize % ENDS.len()];
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_arrowheads(v.current, &ids, Some(a), Some(b)));
            }
            OpD::Flip(h) => {
                self.flip_together(&ids, h);
            }
            OpD::AlignMenu => {
                let mut v: Vec<bar::Choice> = ALIGNMENTS.iter().enumerate().map(|(k, n)| op(crate::lang::trc("vertical", n), "", od(OpD::Align(k as u8)))).collect();
                v.extend([rule(), op("Distribuir en horizontal", "", od(OpD::Distribute(true))), op("Distribuir en vertical", "", od(OpD::Distribute(false)))]);
                v.extend(curve_edit::size_items());
                let (to_page, drawing) = self.slides().map(|v| (v.extra.to_page, v.drawing.is_some()))?;
                v.push(rule());
                v.extend([(if drawing { "Alinear con la página" } else { "Alinear con la diapositiva" }, true), ("Alinear entre sí", false)].map(|(n, on)| op(format!("{}{}", if on == to_page { "✓ " } else { bar::NO_MARK }, crate::lang::tr(n)), "", at_hand::at_hand(at_hand::AtHand::ToPage(on)))));
                self.menu_op(Op::Drawing(d), v);
            }
            OpD::Align(_) | OpD::Distribute(_) => {
                let bboxes = self.selected();
                let (page, to_page) = self.slides().map(|v| (v.sizes(), v.extra.to_page))?;
                // Turned ones, by the room they take up.
                let taken: Vec<(u32, [f32; 4])> = self.slides().map(|v| bboxes.iter().map(|(id, c)| (*id, transform::extent(*c, v.shape(*id).map_or(0., |f| f.rotation)))).collect()).unwrap_or_default();
                let new_items = match d {
                    OpD::Align(k) => align(&taken, k, page, to_page),
                    OpD::Distribute(h) => distribute(&taken, h, to_page.then_some(page)),
                    _ => vec![],
                };
                let of = |v: &[(u32, [f32; 4])], id: u32| v.iter().find(|x| x.0 == id).map_or([0.; 4], |x| x.1);
                let new_items: Vec<(u32, [f32; 4])> = new_items.into_iter().map(|(id, n)| {
                    let (c, t) = (of(&bboxes, id), of(&taken, id));
                    (id, [c[0] + n[0] - t[0], c[1] + n[1] - t[1], c[2], c[3]])
                }).collect();
                if new_items.is_empty() {
                    self.notify(if matches!(d, OpD::Distribute(_)) { "Para distribuir hacen falta tres formas o más" } else { "Elige antes una forma" });
                    return None;
                }
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_boxes(v.current, &new_items));
            }
            OpD::Grid => self.snap_cmd(draw_snap::SnapCmd::Grid),
            OpD::NewPage => {
                self.with_slides(|v, _| {
                    v.leave_text();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    // Like the one there is: the first layout of an ODG that was opened has a title.
                    let like = e.layout_of(v.current).unwrap_or(0);
                    let i = e.new_slide(Some(v.current), like)?;
                    v.go_to(i)
                });
            }
            OpD::Export(svg) => {
                if let Some(d) = self.slides().and_then(|v| v.drawing.as_mut()) {
                    d.export_sel.clear();
                }
                return self.request_image(svg);
            }
            OpD::Tool(c) => return self.draw_cmd(c),
        }
        None
    }
    /// Esc drops the drawing tool. Says whether the key was used.
    pub(in crate::ui) fn drawing_key(&mut self, k: Key) -> bool {
        if self.placing_key(k) {
            return true;
        }
        let Some(v) = self.slides() else { return false };
        if k != Key::Esc || v.tool().is_none() {
            return false;
        }
        if v.extra.path.take().is_none() && v.extra.pens.marker.take().is_none() {
            if let Some(d) = v.drawing.as_mut() {
                d.herr = Herr::Choose;
                d.locked = false;
            }
        }
        v.gesture = Gesture::Nothing;
        true
    }
    /// Whether a tool is the one held, or the grid is on.
    pub(in crate::ui) fn tool_held(&self, d: OpD) -> Option<bool> {
        let Some(View::Slides(v)) = self.view() else { return None };
        let now = v.drawing.as_ref()?;
        match d {
            OpD::Herr(k) => Some(TOOLS.get(k as usize) == Some(&now.herr) && !(now.measure && now.herr == Herr::Line)),
            OpD::Tool(draw_cmds::DrawCmd::MeasureTool) => Some(now.measure && now.herr == Herr::Line),
            OpD::Grid => Some(v.grid()),
            _ => None,
        }
    }
    /// Double click on a tool of the bar: it stays for several shapes. `false` if it was not one.
    pub(in crate::ui) fn lock_tool(&mut self, a: Action) -> bool {
        if !matches!(a, Action::Impress(Op::Drawing(OpD::Herr(1..) | OpD::Tool(draw_cmds::DrawCmd::MeasureTool)))) {
            return false;
        }
        let Some(d) = self.slides().and_then(|v| v.drawing.as_mut()).filter(|d| d.herr != Herr::Choose) else { return false };
        d.locked = true;
        true
    }
    /// Press with a drawing tool.
    pub(super) fn tool_click(&mut self, sx: f32, sy: f32) {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.leave_text();
        v.sel.clear();
        let p = if v.tool() == Some(Herr::Connector) { v.snap((sx, sy)) } else { v.snap_corner((sx, sy)) };
        v.gesture = match v.tool() {
            Some(Herr::Freehand) => Gesture::Freehand { points: vec![(sx, sy)] },
            Some(_) => Gesture::Create { from: p, until: p },
            None => Gesture::Nothing,
        };
    }
    /// Drag of the drawing gestures.
    pub(super) fn drawing_drag(&mut self, sx: f32, sy: f32) -> Cursor {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return Cursor::Arrow };
        let k = v.position.k.max(0.01);
        // The ends of a line look for the glue points of a shape, not for its edges.
        let glued = matches!(v.gesture, Gesture::Endpoint { .. }) || v.tool() == Some(Herr::Connector);
        let p = if glued { v.snap((sx, sy)) } else { v.snap_corner((sx, sy)) };
        let (shift, linear) = (v.extra.mods.shift && v.tool() != Some(Herr::Connector), matches!(v.tool(), Some(Herr::Line | Herr::Arrow)));
        match &mut v.gesture {
            Gesture::Create { from, until } => *until = if shift { transform::straight(*from, p, linear) } else { p },
            Gesture::Freehand { points } => {
                let u = points.last().copied().unwrap_or((sx, sy));
                if (u.0 - sx).hypot(u.1 - sy) * k >= 2. && points.len() < 20_000 {
                    points.push((sx, sy));
                }
            }
            Gesture::Endpoint { point, other, .. } => *point = if shift { transform::straight(*other, p, true) } else { p },
            _ => {}
        }
        Cursor::Crosshair
    }
    /// Release of the drawing gestures.
    pub(super) fn drawing_release(&mut self, g: Gesture) {
        let Some(v) = self.slides() else { return };
        if let Gesture::Create { from, until } = &g {
            if let Some(k) = v.extra.place.take() {
                return self.place_shape(k, *from, *until);
            }
        }
        let k = v.position.k.max(0.01);
        let herr = v.tool().unwrap_or_default();
        let forma_lib = v.drawing.as_ref().and_then(|d| d.forma_lib);
        let connector = v.drawing.as_ref().map(|d| d.connector).unwrap_or_default();
        let measure = v.drawing.as_ref().is_some_and(|d| d.measure);
        match g {
            Gesture::Create { from, until } => {
                let short = (until.0 - from.0).hypot(until.1 - from.1) * k < 4.;
                let linear = matches!(herr, Herr::Line | Herr::Arrow | Herr::Connector);
                // A click without dragging leaves a shape of a usual size.
                let until = if !short {
                    until
                } else if linear {
                    (from.0 + 100., from.1)
                } else if herr == Herr::Text {
                    (from.0 + 200., from.1 + 30.)
                } else {
                    (from.0 + 100., from.1 + 70.)
                };
                let (from, until) = if short { (from, until) } else { v.created(from, until) };
                let bbox = [from.0.min(until.0), from.1.min(until.1), (until.0 - from.0).abs().max(1.), (until.1 - from.1).abs().max(1.)];
                let mut joins = [None, None];
                let (mut a, mut b) = (from, until);
                if herr == Herr::Connector {
                    if let Some((u, q)) = v.union_at(from, None) {
                        (joins[0], a) = (Some(u), q);
                        v.as_dropped(&mut joins, 0, from, q);
                    }
                    if let Some((u, q)) = v.union_at(until, None).filter(|x| Some(x.0.shape) != joins[0].map(|u| u.shape)) {
                        (joins[1], b) = (Some(u), q);
                        v.as_dropped(&mut joins, 1, until, q);
                    }
                }
                let text = herr == Herr::Text;
                let away = if measure { v.measure_side(a, b) } else { 0. };
                self.with_slides(|v, _| {
                    let i = v.current;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let id = match herr {
                        Herr::Line if measure => e.insert_dimension(i, a, b, away)?,
                        Herr::Line => e.insert_line(i, a, b, ["none", "none"], [None, None])?,
                        Herr::Arrow => e.insert_line(i, a, b, ["none", "triangle"], joins)?,
                        Herr::Connector => e.insertar_conector(i, a, b, ["none", "triangle"], joins, connector)?,
                        Herr::Rect => e.insert_geometry(i, crate::lang::tr("Rectángulo"), "rect", bbox)?,
                        Herr::Ellipse => e.insert_geometry(i, crate::lang::tr("Elipse"), "ellipse", bbox)?,
                        Herr::Shape => {
                            let (n, g) = forma_lib.unwrap_or(draw_shapes::DEFAULT);
                            e.insert_geometry(i, crate::lang::tr(n), g, bbox)?
                        }
                        Herr::Text => e.insert_text_box(i, bbox)?,
                        _ => return Ok(()),
                    };
                    v.sel = vec![id];
                    let step = e.last_step();
                    if text {
                        v.extra.fresh = Some((i, id, step));
                        v.text = Some(InText { shape: id, body: 0, cur: BodyPos::default(), anchor: BodyPos::default(), pending: vec![], x: None });
                    }
                    Ok(())
                });
                let fonts = &mut self.fonts;
                if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    // Like Draw: one shape per tool pick.
                    // A tool taken with a double click stays until Esc.
                    if let Some(d) = v.drawing.as_mut().filter(|d| !d.locked) {
                        d.herr = Herr::Choose;
                        d.measure = false;
                    }
                    if text {
                        v.ensure(fonts);
                        if let Some(t) = v.text.clone() {
                            let c = v.shape(t.shape).and_then(|f| f.text.as_ref()).map_or(0, |x| x.body);
                            if let Some(x) = &mut v.text {
                                x.body = c;
                            }
                        }
                    }
                }
            }
            Gesture::Freehand { points } if v.extra.path.is_some() => self.finish_path(&points),
            Gesture::Freehand { points } if v.extra.pens.marker.is_some() => self.finish_stroke(&points),
            Gesture::Freehand { points } => {
                if points.len() < 2 {
                    return;
                }
                // Closed if it ends near where it started.
                let (a, b) = (points[0], points[points.len() - 1]);
                let closed = points.len() > 3 && (a.0 - b.0).hypot(a.1 - b.1) * k < 10.;
                let points = simplify(&points, 0.6 / k);
                self.with_slides(|v, _| {
                    let id = v.editor.as_mut().ok_or("no se puede editar")?.insert_freeform(v.current, &points, closed)?;
                    v.sel = vec![id];
                    Ok(())
                });
                if let Some(d) = self.slides().and_then(|v| v.drawing.as_mut()).filter(|d| !d.locked) {
                    d.herr = Herr::Choose;
                }
            }
            Gesture::Endpoint { id, k: side, other, point } => {
                let i = v.current;
                let before = v.editor.as_mut().map(|e| e.joins(i, id)).unwrap_or_default();
                let connector = before.iter().any(Option::is_some);
                let mut joins = before;
                let mut point = point;
                joins[side as usize] = None;
                if connector {
                    if let Some((u, q)) = v.union_at(point, Some(id)) {
                        let at = std::mem::replace(&mut point, q);
                        joins[side as usize] = Some(u);
                        v.as_dropped(&mut joins, side as usize, at, q);
                    }
                }
                let (a, b) = if side == 0 { (point, other) } else { (other, point) };
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_ends(v.current, id, a, b, joins));
            }
            _ => {}
        }
    }
    /// Right-click menu of a drawing.
    pub(super) fn drawing_menu(&mut self, x: f32, y: f32) {
        // A right click may be the first thing done to a file: its shapes are known once it is ready to edit.
        let _ = self.prepare_slides();
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(f);
        let s = v.position;
        let od = |d: OpD| Action::Impress(Op::Drawing(d));
        let mut o = vec![];
        if inside(s.panel, x, y) {
            if let Some(i) = v.thumb_at(x, y) {
                let _ = v.go_to(i);
                v.panel_focus = true;
                o.extend([op("Página nueva", "Ctrl+M", od(OpD::NewPage)), op("Duplicar página", "Ctrl+D", Action::Impress(Op::Duplicate)), op("Eliminar página", "Supr", Action::Impress(Op::DeleteSlide)), op("Insertar páginas de un archivo…", "", deck::deck(deck::DeckCmd::Pages)), op("Extraer páginas…", "", deck::deck(deck::DeckCmd::Extract)), op("Girar la página a la derecha", "", deck::deck(deck::DeckCmd::TurnPage(true))), op("Girar la página a la izquierda", "", deck::deck(deck::DeckCmd::TurnPage(false))), rule(), op("Página…", "", od(OpD::Tool(draw_cmds::DrawCmd::PageDialog))), op("Fondo…", "", Action::Impress(Op::Master(super::OpP::BackgroundMenu)))]);
                o.splice(3..3, App::move_entries());
            } else {
                v.panel_focus = true;
                o = App::empty_panel_menu(true);
            }
        } else {
            v.panel_focus = false;
            let (sx, sy) = v.to_slide(x, y);
            match v.shape_at(sx, sy) {
                Some(id) => {
                    if !v.sel.contains(&id) && v.text.as_ref().is_none_or(|t| t.shape != id) {
                        v.leave_text();
                        v.sel = vec![id];
                    }
                    let multiline = v.sel.len() > 1;
                    o.extend(draw_cmds::context_items(v, id));
                    o.push(op("Estilo de relleno…", "", od(OpD::Tool(draw_cmds::DrawCmd::FillMenu))));
                    o.push(op("Capa…", "", od(OpD::Tool(draw_cmds::DrawCmd::LayersDialog))));
                    o.extend([op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), rule()]);
                    let cells = (v.menu_on_cell(id, sx, sy) && !multiline).then_some(o.len());
                    if multiline {
                        o.push(op("Agrupar", "", Action::Impress(Op::Group)));
                    } else if v.shape(id).is_some_and(|f| f.group) {
                        o.push(op("Desagrupar", "", Action::Impress(Op::Ungroup)));
                    }
                    if let Some(at) = cells {
                        o.splice(at..at, self.table_options().into_iter().chain(self.cell_menu()).chain([rule()]));
                    }
                    o.extend([op("Girar 90° a la derecha", "", Action::Impress(Op::Rotate(90))), op("Voltear horizontalmente", "", od(OpD::Flip(true))), op("Alinear…", "", od(OpD::AlignMenu)), rule()]);
                    o.extend(self.shape_options(id));
                    if multiline {
                        o.push(op("Invertir el orden", "", od(OpD::Tool(draw_cmds::DrawCmd::Reverse))));
                    }
                    o.push(op("Ver de cerca lo elegido", "", od(OpD::Tool(draw_cmds::DrawCmd::ZoomSelection))));
                    o.extend([op("Traer al frente", "", Action::Impress(Op::ToFront(true))), op("Adelante un puesto", "Ctrl+Mayús+RePág", objects::obj(objects::OpO::Step(true))), op("Atrás un puesto", "Ctrl+Mayús+AvPág", objects::obj(objects::OpO::Step(false))), op("Enviar al fondo", "", Action::Impress(Op::ToFront(false))), op("Delante de un objeto…", "", objects::obj(objects::OpO::Beside(true))), op("Detrás de un objeto…", "", objects::obj(objects::OpO::Beside(false))), op("Eliminar", "Supr", Action::Impress(Op::DeleteShapes))]);
                }
                None => {
                    v.leave_text();
                    v.sel.clear();
                    o.extend([op("Pegar", "Ctrl+V", Action::Paste), op("Seleccionar todo", "Ctrl+A", Action::All), rule(), op("Página nueva", "Ctrl+M", od(OpD::NewPage)), op("Ver la página entera", "Ctrl+0", Action::Zoom(0)), op("Página…", "", od(OpD::Tool(draw_cmds::DrawCmd::PageDialog))), op("Fondo…", "", Action::Impress(Op::Master(super::OpP::BackgroundMenu))), op("Capas…", "", od(OpD::Tool(draw_cmds::DrawCmd::LayersDialog)))]);
                    o.splice(4..4, draw_cmds::view_items(v));
                    o.splice(0..0, group_edit::menu(v));
                }
            }
        }
        if !o.is_empty() {
            self.menu_pos = (x, y);
            self.open_menu(x, y, o);
        }
    }
    /// Toolbar of the drawings.
    pub(in crate::ui) fn drawing_bar(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        use bar::Icon;
        let y = TAB_HEIGHT + BAR_HEIGHT;
        let height = bar::FORMAT_BAR_HEIGHT;
        o.push(Command::Rect { x: 0., y, w: aw, h: height, color: t.bar });
        o.push(Command::Rect { x: 0., y: y + height - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
        let Some(v) = self.slides() else { return };
        let e = v.appearance();
        let (herr, grid) = (v.drawing.as_ref().map_or(Herr::Choose, |d| d.herr), v.grid());
        let connector = v.drawing.as_ref().map(|d| d.connector).unwrap_or_default();
        let measure = v.drawing.as_ref().is_some_and(|d| d.measure);
        let drawing_curve = v.extra.curves.pen.is_some() || v.editing_points();
        let m = y + height / 2.;
        enum B {
            I(Icon, Action),
            A(Icon, bool, Action),
            H(Herr),
            D(&'static str, bool, Action),
            L(String, f32, Action),
            /// The last colour, and an arrow for another: the filling or that of the letters.
            C(bool),
            Separator,
        }
        use B::*;
        let od = |d: OpD| Action::Impress(Op::Drawing(d));
        let mut v = vec![I(Icon::Undo, Action::Undo), I(Icon::Redo, Action::Redo), Separator];
        v.extend(TOOLS.iter().map(|h| H(*h)));
        // The connector tool's kind menu, right after it.
        let k = 1 + v.iter().position(|b| matches!(b, H(Herr::Connector))).unwrap_or(v.len() - 1);
        v.insert(k, D("v", false, od(OpD::Tool(draw_cmds::DrawCmd::ConnectorMenu))));
        // The dimension line tool, after the arrow.
        let k = 1 + v.iter().position(|b| matches!(b, H(Herr::Arrow))).unwrap_or(v.len() - 1);
        v.insert(k, D("cota", measure && herr == Herr::Line, od(OpD::Tool(draw_cmds::DrawCmd::MeasureTool))));
        v.extend([
            L("Formas".into(), 74., od(OpD::ShapesMenu)),
            D("curva", drawing_curve, curve_edit::curve(curve_edit::CurveCmd::Menu)),
            D("img", false, Action::Image),
            Separator,
            C(true),
            D("v", false, od(OpD::Tool(draw_cmds::DrawCmd::FillMenu))),
            D("color", false, Action::Impress(Op::OutlineMenu)),
            L("Grosor".into(), 70., od(OpD::WidthMenu)),
            L("Trazo".into(), 62., od(OpD::DashMenu)),
            I(Icon::Brush, Action::Letters(letters::Op::Brush)),
            Separator,
            L("Organizar".into(), 88., Action::Impress(Op::ArrangeMenu)),
            L("Alinear".into(), 72., od(OpD::AlignMenu)),
            Separator,
            D("rejilla", grid, od(OpD::Grid)),
            Separator,
            D("N", e.bold, Action::Bold),
            D("K", e.italic, Action::Italic),
            D("S", e.underline, Action::Underline),
            C(false),
            L(e.font.clone(), 96., Action::FontsMenu),
            L(if e.size > 0. { crate::regional::decimal(format!("{}", (e.size * 10.).round() / 10.)) } else { String::new() }, 44., Action::MenuSize),
            L("Puntas".into(), 68., od(OpD::ArrowheadsMenu)),
        ]);
        v.extend(TAIL.iter().map(|a| match a {
            Action::HAlign(k) => A([Icon::Left, Icon::Center, Icon::Right, Icon::Justify][*k as usize % 4], e.align == *k as _, *a),
            Action::ListText(n) => A(if *n { Icon::Numbers } else { Icon::Bullets }, e.list == if *n { 2 } else { 1 }, *a),
            _ => D("x²", e.position != 0, *a),
        }));
        for b in &mut v {
            if let L(s, w, a) = b {
                if !bar::is_document_cmd(Some(*a)) {
                    *w = w.max(self.width(s, SIZE, false) + 26.);
                }
            }
        }
        let widths: Vec<f32> = v
            .iter()
            .map(|b| match b {
                Separator => 7.,
                I(..) | A(..) | H(_) => 29.,
                C(_) => picker::COLOR_BUTTON,
                D("N" | "K" | "S", ..) => 27.,
                D("v", ..) => 13.,
                D(..) => 29.,
                L(_, w, _) => w + 2.,
            })
            .collect();
        let what: Vec<Option<(Action, bool)>> = v
            .iter()
            .map(|b| match b {
                I(_, a) | L(_, _, a) => Some((*a, false)),
                A(_, on, a) | D(_, on, a) => Some((*a, *on)),
                C(fill) => Some((Action::MenuColor(*fill), false)),
                H(h) => Some((od(OpD::Herr(TOOLS.iter().position(|x| x == h).unwrap_or(0) as u8)), herr == *h)),
                Separator => None,
            })
            .collect();
        let mut x = 6.;
        let mut v: Vec<Option<B>> = v.into_iter().map(Some).collect();
        for s in self.fit_bar(crate::ui::shared::buttons::Bar::Drawing, &widths, &what, aw) {
            let Some(b) = self.paint_slot(o, &mut x, s, t).and_then(|i| v[i].take()) else { continue };
            let (c, a) = match b {
                Separator => {
                    o.push(Command::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: height - 16., color: t.line });
                    x += 7.;
                    continue;
                }
                C(fill) => {
                    self.color_button(o, x, fill, t);
                    x += picker::COLOR_BUTTON;
                    continue;
                }
                I(i, a) => {
                    let c = self.checkbox(o, x, 28., false, a, t);
                    let gray = a == Action::Undo && !e.can.0 || a == Action::Redo && !e.can.1;
                    self.icon(o, i, c[0] + 14., m, if gray { t.line } else { t.text }, t);
                    x += 29.;
                    (c, a)
                }
                A(i, active, a) => {
                    let c = self.checkbox(o, x, 28., active, a, t);
                    self.icon(o, i, c[0] + 14., m, t.text, t);
                    x += 29.;
                    (c, a)
                }
                H(h) => {
                    let k = TOOLS.iter().position(|x| *x == h).unwrap_or(0) as u8;
                    let a = od(OpD::Herr(k));
                    let c = self.checkbox(o, x, 28., herr == h && !(measure && h == Herr::Line), a, t);
                    if h == Herr::Connector {
                        draw_cmds::connector_icon(o, connector, c[0] + 14., m, t.text);
                    } else {
                        tool_icon(o, h, c[0] + 14., m, t.text);
                    }
                    x += 29.;
                    (c, a)
                }
                D(s, active, a) => {
                    let w = match s {
                        "N" | "K" | "S" => 26.,
                        "v" => 12.,
                        _ => 28.,
                    };
                    let c = self.checkbox(o, x, w, active, a, t);
                    let (cx, cy) = (c[0] + w / 2., m);
                    // B, I and U in English, like the other toolbars.
                    let letter = crate::ui::bar::format_letter(s, a);
                    match s {
                        "img" => {
                            o.extend(render::frame(cx - 7., cy - 6., 14., 12., 1.3, t.text));
                            o.push(Command::Polygon { points: vec![(cx - 6., cy + 5.), (cx - 1., cy - 1.), (cx + 2., cy + 2.), (cx + 4., cy), (cx + 6., cy + 5.)], color: t.text });
                        }
                        "curva" => curve_edit::icon(o, cx, cy, t),
                        "color" => {
                            o.extend(render::frame(cx - 6., cy - 7., 12., 10., 1.6, t.text));
                            o.push(Command::Rect { x: cx - 7., y: cy + 5., w: 14., h: 3., color: 0x2F6FB3 });
                        }
                        "cota" => draw_cmds::measure_icon(o, cx, cy, t.text),
                        "v" => {
                            for (a0, b0) in [((cx - 3., m - 1.5), (cx, m + 1.5)), ((cx, m + 1.5), (cx + 3., m - 1.5))] {
                                o.push(Command::Line { x0: a0.0, y0: a0.1, x1: b0.0, y1: b0.1, thickness: 1.3, color: t.muted, dash: Dash::Solid });
                            }
                        }
                        "rejilla" => {
                            for i in 0..4 {
                                for j in 0..4 {
                                    o.push(Command::Rect { x: cx - 6. + i as f32 * 4., y: cy - 6. + j as f32 * 4., w: 1.6, h: 1.6, color: t.text });
                                }
                            }
                        }
                        "N" | "K" => {
                            let face = self.fonts.find("Carlito", s == "N", s == "K");
                            let shape = self.fonts.shape_text(&face, letter);
                            o.push(Command::Text { x: cx - shape.width * 7.5, y: cy + 5., size: 15., color: t.text, shape, rotation: 0. });
                        }
                        _ => {
                            self.label(o, letter, cx, cy, 15., t.text, true);
                        }
                    }
                    x += w + 1.;
                    (c, a)
                }
                L(s, w, a) => {
                    let c = self.checkbox(o, x, w, a == od(OpD::ShapesMenu) && herr == Herr::Shape, a, t);
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
                    self.clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    let fx = x + w - 9.;
                    for (a0, b0) in [((fx - 3., m - 1.5), (fx, m + 1.5)), ((fx, m + 1.5), (fx + 3., m - 1.5))] {
                        o.push(Command::Line { x0: a0.0, y0: a0.1, x1: b0.0, y1: b0.1, thickness: 1.3, color: t.muted, dash: Dash::Solid });
                    }
                    x += w + 2.;
                    (c, a)
                }
            };
            if let Action::Impress(op) = a {
                if inside(c, self.mouse.0, self.mouse.1) {
                    let s = op_help(op);
                    if !s.is_empty() {
                        self.help = Some((s, c[0], c[1] + c[3]));
                    }
                }
            }
        }
        self.more_buttons(o, x, m, t);
    }
}

/// Icon of a tool, centred on (x, y).
fn tool_icon(o: &mut Vec<Command>, h: Herr, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32)| o.push(Command::Line { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: y + b.1, thickness: 1.4, color: c, dash: Dash::Solid });
    match h {
        Herr::Choose => o.push(Command::Polygon { points: [(-4., -7.), (-4., 6.), (-1., 3.), (2., 8.), (4., 7.), (1., 2.), (5., 2.)].iter().map(|p| (x + p.0, y + p.1)).collect(), color: c }),
        Herr::Line => l(o, (-7., 6.), (7., -6.)),
        Herr::Arrow => {
            l(o, (-7., 6.), (6., -5.));
            o.push(Command::Polygon { points: [(7., -7.), (1., -5.), (5., -1.)].iter().map(|p| (x + p.0, y + p.1)).collect(), color: c });
        }
        Herr::Connector => {
            o.extend(render::frame(x - 8., y + 2., 6., 5., 1.3, c));
            o.extend(render::frame(x + 2., y - 7., 6., 5., 1.3, c));
            l(o, (-5., 2.), (-5., -4.5));
            l(o, (-5., -4.5), (2., -4.5));
        }
        Herr::Freehand => {
            let v: Vec<(f32, f32)> = (0..=12).map(|i| i as f32 / 12.).map(|t| (-7. + 14. * t, 4. * (t * 9.).sin() - 1.)).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Rect => o.extend(render::frame(x - 7., y - 5., 14., 10., 1.4, c)),
        Herr::Ellipse => {
            let v: Vec<(f32, f32)> = (0..=20).map(|i| i as f32 / 20. * std::f32::consts::TAU).map(|t| (7.5 * t.cos(), 5.5 * t.sin())).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Shape => {
            let v: Vec<(f32, f32)> = (0..=10).map(|i| {
                let a = (i as f32 * 36. - 90.).to_radians();
                let r = if i % 2 == 0 { 7.5 } else { 3.2 };
                (r * a.cos(), r * a.sin() + 0.8)
            }).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Text => {
            l(o, (-6., -6.), (6., -6.));
            l(o, (0., -6.), (0., 7.));
            l(o, (-2.5, 7.), (2.5, 7.));
        }
    }
}

/// Drops points that add nothing to a freehand line (Ramer-Douglas-Peucker).
pub(in crate::ui) fn simplify(v: &[(f32, f32)], tol: f32) -> Vec<(f32, f32)> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let mut save = vec![false; v.len()];
    save[0] = true;
    save[v.len() - 1] = true;
    let mut stack = vec![(0, v.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (p, q) = (v[a], v[b]);
        let l = (q.0 - p.0).hypot(q.1 - p.1);
        let far = |r: (f32, f32)| if l < 1e-6 { (r.0 - p.0).hypot(r.1 - p.1) } else { ((q.0 - p.0) * (p.1 - r.1) - (p.0 - r.0) * (q.1 - p.1)).abs() / l };
        let Some((k, d)) = (a + 1..b).map(|k| (k, far(v[k]))).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if d > tol {
            save[k] = true;
            stack.push((a, k));
            stack.push((k, b));
        }
    }
    v.iter().zip(save).filter(|x| x.1).map(|x| *x.0).collect()
}

#[path = "draw_export.rs"]
pub(super) mod draw_export;
pub(super) use draw_export::extent;
#[path = "draw_layers.rs"]
mod draw_layers;
#[path = "draw_page.rs"]
pub(super) mod draw_page;
#[path = "draw_image.rs"]
pub(in crate::ui) mod draw_image;
#[path = "draw_names.rs"]
pub(super) mod draw_names;
#[path = "draw_area.rs"]
pub(super) mod draw_area;
#[path = "draw_measure.rs"]
mod draw_measure;
#[path = "draw_style.rs"]
pub(super) mod draw_style;
#[path = "draw_cmds.rs"]
pub(super) mod draw_cmds;
pub(in crate::ui) use draw_cmds::connector_distance;
pub(in crate::ui) use draw_cmds::{view_items, DrawCmd};
#[path = "draw_svg.rs"]
pub(super) mod draw_svg;
#[path = "draw_snap.rs"]
pub(in crate::ui) mod draw_snap;
#[path = "draw_shapes.rs"]
pub(in crate::ui) mod draw_shapes;
pub(in crate::ui) use draw_shapes::LIBRARY;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_have_a_size_in_the_bar_and_the_rest_a_menu() {
        let mut b = crate::ui::tests::Bench::new();
        // Without documents there is nothing to make bold.
        b.app.suite.component = crate::component::Component::Draw;
        b.app.key(Key::Char('n'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(b.app.is_current_drawing());
        b.paint();
        let has = |b: &crate::ui::tests::Bench, a: Action| b.app.areas.iter().any(|x| x.1 == a);
        // Every button is in the bar or in the "»" menu, with a name.
        b.app.menu = None;
        let hidden = b.app.hidden.clone();
        assert_eq!(has(&b, Action::HiddenButtons), !hidden.is_empty());
        for a in [Action::MenuSize, Action::ListText(true)] {
            assert!(has(&b, a) != hidden.iter().any(|h| h.0 == a), "{a:?}");
        }
        // The lists of a dialog are walked from what they have chosen.
        b.app.make(Action::Impress(Op::Drawing(OpD::Tool(draw_cmds::DrawCmd::PageDialog))));
        b.paint();
        let open = b.app.areas.iter().filter(|x| matches!(x.1, Action::Dialog(crate::ui::dialog::Act::DropDown(_)))).map(|x| x.1).nth(1).unwrap();
        b.app.make(open);
        assert_eq!(b.app.menu.as_ref().unwrap().which, Some(1), "horizontal");
        b.app.key(Key::Home, Mods::default(), None);
        assert_eq!(b.app.menu.as_ref().unwrap().which, Some(0));
        b.app.key(Key::End, Mods::default(), None);
        assert_eq!(b.app.menu.as_ref().unwrap().which, Some(1));
    }
    #[test]
    fn align_and_distribute() {
        let c = [(1, [10., 10., 20., 20.]), (2, [50., 30., 10., 40.]), (3, [100., 0., 30., 10.])];
        let a = align(&c, 0, (500., 400.), false);
        assert!(a.iter().all(|x| x.1[0] == 10.));
        let a = align(&c, 2, (500., 400.), false);
        assert!(a.iter().all(|x| x.1[0] + x.1[2] == 130.));
        let a = align(&c, 4, (500., 400.), false);
        assert!(a.iter().all(|x| x.1[1] + x.1[3] / 2. == 35.));
        // One shape goes to the page.
        assert_eq!(align(&c[..1], 1, (500., 400.), false)[0].1, [240., 10., 20., 20.]);
        let d = distribute(&c, true, None);
        let gaps: Vec<f32> = d.windows(2).map(|w| w[1].1[0] - (w[0].1[0] + w[0].1[2])).collect();
        assert!((gaps[0] - gaps[1]).abs() < 1e-4 && d[0].1[0] == 10. && d[2].1[0] == 100.);
        assert!(distribute(&c[..2], false, None).is_empty());
    }
    #[test]
    fn freehand_without_extra_points() {
        let v: Vec<(f32, f32)> = (0..100).map(|i| (i as f32, 0.)).chain((0..50).map(|i| (99., i as f32))).collect();
        let s = simplify(&v, 0.5);
        assert_eq!(s, vec![(0., 0.), (99., 0.), (99., 49.)]);
    }
    #[test]
    fn endpoints_and_spots_of_a_shape() {
        let f = ShapeView { bbox: [10., 20., 100., 50.], flip: (true, false), line: true, ..Default::default() };
        assert_eq!(ends(&f), [(110., 20.), (10., 70.)]);
        let r = ShapeView { bbox: [0., 0., 100., 50.], rotation: 90., ..Default::default() };
        let p = shape_pos(&r, 0);
        assert!((p.0 - 75.).abs() < 1e-3 && (p.1 - 25.).abs() < 1e-3, "{p:?}");
        assert_eq!(nearest_site(&ShapeView { bbox: [0., 0., 10., 10.], ..Default::default() }, (100., 5.)), 3);
    }
}
