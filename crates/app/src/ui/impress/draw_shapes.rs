//! RustyDraw's shape library: the groups of LibreOffice Draw's toolbar (basic shapes, symbol
//! shapes, block arrows, flowchart, callouts, stars) in a gallery of previews drawn from the
//! same preset geometry the slides use. Only painted while it is open.
use super::*;
use render::figure::{Figure, Paint, Stroke};

pub(in crate::ui) type Entry = (&'static str, &'static str);

const BASIC: &[Entry] = &[
    ("Rectángulo", "rect"),
    ("Rectángulo redondeado", "roundRect"),
    ("Rectángulo con esquina cortada", "snip1Rect"),
    ("Elipse", "ellipse"),
    ("Sector circular", "pie"),
    ("Cuerda", "chord"),
    ("Triángulo", "triangle"),
    ("Triángulo rectángulo", "rtTriangle"),
    ("Trapecio", "trapezoid"),
    ("Rombo", "diamond"),
    ("Paralelogramo", "parallelogram"),
    ("Pentágono", "pentagon"),
    ("Hexágono", "hexagon"),
    ("Heptágono", "heptagon"),
    ("Octágono", "octagon"),
    ("Decágono", "decagon"),
    ("Cruz", "plus"),
    ("Anillo", "donut"),
    ("Arco de bloque", "blockArc"),
    ("Cilindro", "can"),
    ("Cubo", "cube"),
    ("Esquina doblada", "foldedCorner"),
    ("Marco", "frame"),
    ("Lágrima", "teardrop"),
    ("Dodecágono", "dodecagon"),
    ("Arco", "arc"),
    ("Cuarto de círculo", "pieWedge"),
    ("Esquina en L", "corner"),
    ("Medio marco", "halfFrame"),
    ("Banda diagonal", "diagStripe"),
    ("Placa", "plaque"),
    ("Una esquina redondeada", "round1Rect"),
    ("Dos esquinas redondeadas", "round2SameRect"),
    ("Esquinas opuestas redondeadas", "round2DiagRect"),
    ("Dos esquinas cortadas", "snip2SameRect"),
    ("Esquinas opuestas cortadas", "snip2DiagRect"),
    ("Una esquina redondeada y otra cortada", "snipRoundRect"),
];
const SYMBOLS: &[Entry] = &[
    ("Cara sonriente", "smileyFace"),
    ("Sol", "sun"),
    ("Luna", "moon"),
    ("Rayo", "lightningBolt"),
    ("Corazón", "heart"),
    ("Nube", "cloud"),
    ("Prohibido", "noSmoking"),
    ("Bisel", "bevel"),
    ("Onda", "wave"),
    ("Dobles corchetes", "bracketPair"),
    ("Dobles llaves", "bracePair"),
    ("Corchete izquierdo", "leftBracket"),
    ("Corchete derecho", "rightBracket"),
    ("Llave izquierda", "leftBrace"),
    ("Llave derecha", "rightBrace"),
    ("Más", "mathPlus"),
    ("Menos", "mathMinus"),
    ("Multiplicar", "mathMultiply"),
    ("Igual", "mathEqual"),
    ("Dividir", "mathDivide"),
    ("Onda doble", "doubleWave"),
];
const ARROWS: &[Entry] = &[
    ("Flecha a la derecha", "rightArrow"),
    ("Flecha a la izquierda", "leftArrow"),
    ("Flecha arriba", "upArrow"),
    ("Flecha abajo", "downArrow"),
    ("Flecha izquierda y derecha", "leftRightArrow"),
    ("Flecha arriba y abajo", "upDownArrow"),
    ("Flecha en cuatro direcciones", "quadArrow"),
    ("Flecha con muesca", "notchedRightArrow"),
    ("Flecha a rayas", "stripedRightArrow"),
    ("Pentágono de flecha", "homePlate"),
    ("Cheurón", "chevron"),
    ("Flecha doblada", "bentArrow"),
    ("Flecha doblada hacia arriba", "bentUpArrow"),
    ("Llamada de flecha a la derecha", "rightArrowCallout"),
    ("Llamada de flecha a la izquierda", "leftArrowCallout"),
    ("Llamada de flecha arriba", "upArrowCallout"),
    ("Llamada de flecha abajo", "downArrowCallout"),
    ("Flecha a la izquierda y arriba", "leftUpArrow"),
    ("Flecha a los lados y arriba", "leftRightUpArrow"),
];
const FLOWCHART: &[Entry] = &[
    ("Proceso", "flowChartProcess"),
    ("Proceso alternativo", "flowChartAlternateProcess"),
    ("Decisión", "flowChartDecision"),
    ("Datos", "flowChartInputOutput"),
    ("Proceso predefinido", "flowChartPredefinedProcess"),
    ("Almacenamiento interno", "flowChartInternalStorage"),
    ("Documento", "flowChartDocument"),
    ("Terminador", "flowChartTerminator"),
    ("Preparación", "flowChartPreparation"),
    ("Entrada manual", "flowChartManualInput"),
    ("Operación manual", "flowChartManualOperation"),
    ("Conector", "flowChartConnector"),
    ("Conector fuera de página", "flowChartOffpageConnector"),
    ("Tarjeta", "flowChartPunchedCard"),
    ("Cinta perforada", "flowChartPunchedTape"),
    ("Unión", "flowChartSummingJunction"),
    ("O", "flowChartOr"),
    ("Intercalar", "flowChartCollate"),
    ("Extraer", "flowChartExtract"),
    ("Combinar", "flowChartMerge"),
    ("Retraso", "flowChartDelay"),
    ("Disco magnético", "flowChartMagneticDisk"),
    ("Varios documentos", "flowChartMultidocument"),
    ("Datos almacenados", "flowChartOnlineStorage"),
    ("Almacenamiento fuera de línea", "flowChartOfflineStorage"),
    ("Tambor magnético", "flowChartMagneticDrum"),
    ("Cinta magnética", "flowChartMagneticTape"),
    ("Pantalla", "flowChartDisplay"),
    ("Ordenar", "flowChartSort"),
];
const CALLOUTS: &[Entry] = &[
    ("Llamada rectangular", "wedgeRectCallout"),
    ("Llamada rectangular redondeada", "wedgeRoundRectCallout"),
    ("Llamada ovalada", "wedgeEllipseCallout"),
    ("Llamada de nube", "cloudCallout"),
];
const STARS: &[Entry] = &[
    ("Estrella de 4 puntas", "star4"),
    ("Estrella de 5 puntas", "star5"),
    ("Estrella de 6 puntas", "star6"),
    ("Estrella de 7 puntas", "star7"),
    ("Estrella de 8 puntas", "star8"),
    ("Estrella de 10 puntas", "star10"),
    ("Estrella de 12 puntas", "star12"),
    ("Estrella de 16 puntas", "star16"),
    ("Estrella de 24 puntas", "star24"),
    ("Estrella de 32 puntas", "star32"),
    ("Explosión 1", "irregularSeal1"),
    ("Explosión 2", "irregularSeal2"),
];

/// Groups of the gallery: name and shapes.
pub(in crate::ui) const LIBRARY: [(&str, &[Entry]); 6] = [("Formas básicas", BASIC), ("Formas de símbolo", SYMBOLS), ("Flechas de bloque", ARROWS), ("Diagrama de flujo", FLOWCHART), ("Llamadas", CALLOUTS), ("Estrellas", STARS)];

/// What the shapes tool draws until a shape is picked: the star of its icon.
pub(super) const DEFAULT: Entry = ("Estrella de 5 puntas", "star5");

/// The shape `k` of group `cat`, if there is one.
pub(in crate::ui) fn entry(cat: u8, k: u8) -> Option<Entry> {
    LIBRARY.get(cat as usize)?.1.get(k as usize).copied()
}

const COLS: usize = 6;
const CELL: f32 = 38.;
const TABS: f32 = 150.;
const ROW: f32 = 26.;

/// Box of the gallery when it opens at (x, y), group `cat`.
pub(in crate::ui) fn frame(x: f32, y: f32, cat: u8, aw: f32, ah: f32) -> Rect {
    let rows = LIBRARY.iter().map(|g| g.1.len().div_ceil(COLS)).max().unwrap_or(1) as f32;
    let _ = cat;
    let w = TABS + COLS as f32 * CELL + 16.;
    let h = (rows * CELL).max(LIBRARY.len() as f32 * ROW) + 40.;
    [x.min(aw - w - 4.).max(2.), if y + h > ah { (ah - h - 2.).max(2.) } else { y }, w, h]
}

/// Preview of a preset shape in the box `c`, filled and outlined.
pub(in crate::ui) fn preview(o: &mut Vec<Command>, prst: &str, c: Rect, fill: u32, line: u32) {
    let Some(v) = render::geometry::preset(prst, &|_| None, c[2], c[3]) else { return };
    for t in v {
        let fill = t.tint(fill);
        let contours = t.contours.into_iter().map(|(p, closed)| (p.into_iter().map(|q| (c[0] + q.0, c[1] + q.1)).collect(), closed)).collect();
        let fill = t.fill.then_some(Paint::Solid(fill, 1.));
        let stroke = t.line.then_some(Stroke { thickness: 1., color: line, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: render::LineJoin::SHARP });
        o.push(Command::Figure(Box::new(Figure { contours, fill, stroke })));
    }
}

impl App {
    /// Opens the gallery on group `cat`, under the Shapes button or where the last menu was.
    pub(super) fn open_shape_gallery(&mut self, cat: u8) {
        let cat = cat.min(LIBRARY.len() as u8 - 1);
        if let Some(d) = self.slides().and_then(|v| v.drawing.as_mut()) {
            d.grupo_formas = cat;
        }
        let button = self.areas.iter().find(|z| z.1 == Action::Impress(Op::Drawing(OpD::ShapesMenu))).map(|z| z.0);
        let (x, y) = button.map_or(self.menu_pos, |c| (c[0], c[1] + c[3] + 1.));
        self.menu = Some(bar::Menu::new(x, y, bar::List::Gallery(cat)));
        self.menu_pos = (x, y);
    }
    /// The arrows go through the groups and, from the right one, through its shapes.
    pub(in crate::ui) fn shape_gallery_key(&mut self, cat: u8, k: Key) -> Option<Action> {
        let n = LIBRARY[cat as usize].1.len();
        let which = self.menu.as_ref()?.which;
        let to = match (which, k) {
            (None, Key::Up | Key::Down) => {
                let g = LIBRARY.len() as u8;
                self.open_shape_gallery((cat + if k == Key::Up { g - 1 } else { 1 }) % g);
                return None;
            }
            (None, Key::Right | Key::Enter | Key::Tab) => Some(0),
            (Some(i), Key::Enter) => return Some(Action::Impress(Op::Drawing(OpD::Tool(draw_cmds::DrawCmd::Shape(cat, i as u8))))),
            (Some(i), Key::Left) if i % COLS == 0 => None,
            (Some(_), Key::Tab) => None,
            (Some(i), Key::Left) => Some(i - 1),
            (Some(i), Key::Right) => Some((i + 1).min(n - 1)),
            (Some(i), Key::Up) => Some(i.checked_sub(COLS).unwrap_or(i)),
            (Some(i), Key::Down) => Some(if i / COLS < (n - 1) / COLS { (i + COLS).min(n - 1) } else { i }),
            _ => which,
        };
        self.menu.as_mut()?.which = to;
        None
    }
    pub(in crate::ui) fn paint_shape_gallery(&mut self, o: &mut Vec<Command>, x: f32, y: f32, (cat, which): (u8, Option<usize>), aw: f32, ah: f32, t: &Theme) {
        let c = frame(x, y, cat, aw, ah);
        o.push(Command::Overlay { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alpha: 0.18 });
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.bar });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        // The whole box catches clicks, so a click between cells does not close it.
        self.areas.push((c, Action::Impress(Op::Drawing(OpD::Tool(draw_cmds::DrawCmd::Gallery(cat))))));
        let current = self.slides().and_then(|v| v.drawing.as_ref()).and_then(|d| d.forma_lib);
        for (k, (name, _)) in LIBRARY.iter().enumerate() {
            let q = [c[0] + 4., c[1] + 6. + k as f32 * ROW, TABS - 8., ROW - 2.];
            let on = k as u8 == cat;
            if on || inside(q, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if on { t.active_header } else { t.over } });
            }
            self.clipped(o, name, q[0] + 8., q[1] + q[3] / 2., q[2] - 12., SIZE, t.text);
            self.areas.push((q, Action::Impress(Op::Drawing(OpD::Tool(draw_cmds::DrawCmd::Gallery(k as u8))))));
        }
        o.push(Command::Rect { x: c[0] + TABS, y: c[1] + 6., w: 1. / self.e, h: c[3] - 12., color: t.line });
        let mut name = "";
        for (k, (n, prst)) in LIBRARY[cat as usize].1.iter().enumerate() {
            let (i, j) = (k % COLS, k / COLS);
            let q = [c[0] + TABS + 8. + i as f32 * CELL, c[1] + 6. + j as f32 * CELL, CELL - 2., CELL - 2.];
            let over = inside(q, self.mouse.0, self.mouse.1);
            // The one the keyboard is on, if it is on any.
            let on_key = which == Some(k);
            if over && which.is_none() || on_key {
                name = n;
            }
            if over || current == Some((*n, *prst)) {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if over { t.over } else { t.active_header } });
            }
            if on_key {
                o.extend(render::frame(q[0], q[1], q[2], q[3], 1.5, t.accent));
            }
            preview(o, prst, [q[0] + 6., q[1] + 8., q[2] - 12., q[3] - 16.], 0xBFD5EE, t.text);
            self.areas.push((q, Action::Impress(Op::Drawing(OpD::Tool(draw_cmds::DrawCmd::Shape(cat, k as u8))))));
        }
        // Tooltips are off while a menu is open: the name goes at the foot.
        if !name.is_empty() {
            self.clipped(o, name, c[0] + TABS + 10., c[1] + c[3] - 16., c[2] - TABS - 20., SIZE, t.muted);
        }
    }
}
