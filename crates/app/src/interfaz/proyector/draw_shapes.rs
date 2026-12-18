//! RustyDraw's shape library: the groups of LibreOffice Draw's toolbar (basic shapes, symbol
//! shapes, block arrows, flowchart, callouts, stars) in a gallery of previews drawn from the
//! same preset geometry the slides use. Only painted while it is open.
use super::*;
use dibujo::figura::{Figura, Pintura, Trazo};

pub(in crate::interfaz) type Entry = (&'static str, &'static str);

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
pub(in crate::interfaz) const LIBRARY: [(&str, &[Entry]); 6] = [("Formas básicas", BASIC), ("Formas de símbolo", SYMBOLS), ("Flechas de bloque", ARROWS), ("Diagrama de flujo", FLOWCHART), ("Llamadas", CALLOUTS), ("Estrellas", STARS)];

/// What the shapes tool draws until a shape is picked: the star of its icon.
pub(super) const DEFAULT: Entry = ("Estrella de 5 puntas", "star5");

/// The shape `k` of group `cat`, if there is one.
pub(super) fn entry(cat: u8, k: u8) -> Option<Entry> {
    LIBRARY.get(cat as usize)?.1.get(k as usize).copied()
}

const COLS: usize = 6;
const CELL: f32 = 38.;
const TABS: f32 = 150.;
const ROW: f32 = 26.;

/// Box of the gallery when it opens at (x, y), group `cat`.
fn frame(x: f32, y: f32, cat: u8, aw: f32, ah: f32) -> Caja {
    let rows = LIBRARY.iter().map(|g| g.1.len().div_ceil(COLS)).max().unwrap_or(1) as f32;
    let _ = cat;
    let w = TABS + COLS as f32 * CELL + 16.;
    let h = (rows * CELL).max(LIBRARY.len() as f32 * ROW) + 40.;
    [x.min(aw - w - 4.).max(2.), if y + h > ah { (ah - h - 2.).max(2.) } else { y }, w, h]
}

/// Preview of a preset shape in the box `c`, filled and outlined.
pub(super) fn preview(o: &mut Vec<Orden>, prst: &str, c: Caja, fill: u32, line: u32) {
    let Some(v) = dibujo::geometria::prefijada(prst, &|_| None, c[2], c[3]) else { return };
    for t in v {
        let contornos = t.contornos.into_iter().map(|(p, cerrado)| (p.into_iter().map(|q| (c[0] + q.0, c[1] + q.1)).collect(), cerrado)).collect();
        let relleno = t.relleno.then_some(Pintura::Liso(fill, 1.));
        let trazo = t.linea.then_some(Trazo { grosor: 1., color: line, alfa: 1., patron: Patron::Continuo });
        o.push(Orden::Figura(Box::new(Figura { contornos, relleno, trazo })));
    }
}

impl App {
    /// Opens the gallery on group `cat`, under the Shapes button or where the last menu was.
    pub(super) fn open_shape_gallery(&mut self, cat: u8) {
        let cat = cat.min(LIBRARY.len() as u8 - 1);
        if let Some(d) = self.laminas().and_then(|v| v.dib.as_mut()) {
            d.grupo_formas = cat;
        }
        let boton = self.zonas.iter().find(|z| z.1 == Accion::Proyector(Op::Dibujo(OpD::MenuFormas))).map(|z| z.0);
        let (x, y) = boton.map_or(self.pos_menu, |c| (c[0], c[1] + c[3] + 1.));
        self.menu = Some(barra::Menu { x, y, que: barra::Lista::Galeria(cat), cual: None });
        self.pos_menu = (x, y);
    }
    pub(in crate::interfaz) fn paint_shape_gallery(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, cat: u8, aw: f32, ah: f32, t: &Tema) {
        let c = frame(x, y, cat, aw, ah);
        o.push(Orden::Velo { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.barra });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.linea));
        // The whole box catches clicks, so a click between cells does not close it.
        self.zonas.push((c, Accion::Proyector(Op::Dibujo(OpD::Tool(draw_cmds::DrawCmd::Gallery(cat))))));
        let actual = self.laminas().and_then(|v| v.dib.as_ref()).and_then(|d| d.forma_lib);
        for (k, (name, _)) in LIBRARY.iter().enumerate() {
            let q = [c[0] + 4., c[1] + 6. + k as f32 * ROW, TABS - 8., ROW - 2.];
            let on = k as u8 == cat;
            if on || dentro(q, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if on { t.cabecera_activa } else { t.encima } });
            }
            self.recortado(o, name, q[0] + 8., q[1] + q[3] / 2., q[2] - 12., TAM, t.texto);
            self.zonas.push((q, Accion::Proyector(Op::Dibujo(OpD::Tool(draw_cmds::DrawCmd::Gallery(k as u8))))));
        }
        o.push(Orden::Rect { x: c[0] + TABS, y: c[1] + 6., w: 1. / self.e, h: c[3] - 12., color: t.linea });
        let mut nombre = "";
        for (k, (n, prst)) in LIBRARY[cat as usize].1.iter().enumerate() {
            let (i, j) = (k % COLS, k / COLS);
            let q = [c[0] + TABS + 8. + i as f32 * CELL, c[1] + 6. + j as f32 * CELL, CELL - 2., CELL - 2.];
            let encima = dentro(q, self.raton.0, self.raton.1);
            if encima {
                nombre = n;
            }
            if encima || actual == Some((*n, *prst)) {
                o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if encima { t.encima } else { t.cabecera_activa } });
            }
            preview(o, prst, [q[0] + 6., q[1] + 8., q[2] - 12., q[3] - 16.], 0xBFD5EE, t.texto);
            self.zonas.push((q, Accion::Proyector(Op::Dibujo(OpD::Tool(draw_cmds::DrawCmd::Shape(cat, k as u8))))));
        }
        // Tooltips are off while a menu is open: the name goes at the foot.
        if !nombre.is_empty() {
            self.recortado(o, nombre, c[0] + TABS + 10., c[1] + c[3] - 16., c[2] - TABS - 20., TAM, t.tenue);
        }
    }
}
