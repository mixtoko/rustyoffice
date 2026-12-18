//! RustyDraw: the slide editor as a drawing program. Tools for lines, arrows, connectors,
//! freehand lines, shapes and text; line style, rotation, grouping, alignment, snap to grid
//! and zoom. A drawing is a presentation-like document whose pages are slides without
//! placeholders, so pages, undo, saving and printing are the ones RustyImpress has.
use super::*;
use dibujo::Patron;
use presentacion::edicion::{Union, GUIONES};

/// Grid step: half a centimetre, in points.
pub(in crate::interfaz) const REJILLA: f32 = 72. / 2.54 * 0.5;
/// Zoom steps: screen pixels per page point.
const ZOOMS: [f32; 14] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1., 1.25, 1.5, 2., 3., 4., 6., 8.];
/// Distance of the rotation handle above the shape, in screen pixels.
const GIRO_ASA: f32 = 22.;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::interfaz) enum Herr {
    #[default]
    Elegir,
    Linea,
    Flecha,
    Conector,
    Libre,
    Rect,
    Elipse,
    Forma,
    Texto,
}
const HERRAMIENTAS: [Herr; 9] = [Herr::Elegir, Herr::Linea, Herr::Flecha, Herr::Conector, Herr::Libre, Herr::Rect, Herr::Elipse, Herr::Forma, Herr::Texto];

/// Shapes of the shapes menu: name and preset geometry.
pub(in crate::interfaz) const FORMAS_DIBUJO: [(&str, &str); 20] = [
    ("Rectángulo", "rect"),
    ("Rectángulo redondeado", "roundRect"),
    ("Elipse", "ellipse"),
    ("Triángulo", "triangle"),
    ("Triángulo rectángulo", "rtTriangle"),
    ("Rombo", "diamond"),
    ("Paralelogramo", "parallelogram"),
    ("Trapecio", "trapezoid"),
    ("Pentágono", "pentagon"),
    ("Hexágono", "hexagon"),
    ("Octágono", "octagon"),
    ("Estrella", "star5"),
    ("Flecha a la derecha", "rightArrow"),
    ("Flecha a la izquierda", "leftArrow"),
    ("Flecha arriba", "upArrow"),
    ("Flecha abajo", "downArrow"),
    ("Nube", "cloud"),
    ("Corazón", "heart"),
    ("Cilindro", "can"),
    ("Cubo", "cube"),
];
/// Line widths of the menu, in points.
const GROSORES: [f32; 7] = [0.5, 1., 1.5, 2., 3., 4.5, 6.];
/// Line ends of the menu: name, start and end.
const EXTREMOS: [(&str, &str, &str); 8] = [
    ("Sin puntas", "none", "none"),
    ("Flecha al final", "none", "triangle"),
    ("Flecha al principio", "triangle", "none"),
    ("Flechas en los dos extremos", "triangle", "triangle"),
    ("Flecha abierta al final", "none", "arrow"),
    ("Flecha fina al final", "none", "stealth"),
    ("Círculo al final", "none", "oval"),
    ("Rombo al final", "none", "diamond"),
];
const ALINEAR: [&str; 6] = ["Izquierda", "Centro", "Derecha", "Arriba", "Medio", "Abajo"];

/// Drawing orders.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::interfaz) enum OpD {
    Nuevo,
    Herr(u8),
    MenuFormas,
    Forma(u8),
    MenuGrosor,
    Grosor(u8),
    MenuGuion,
    Guion(u8),
    MenuPuntas,
    Puntas(u8),
    MenuGirar,
    /// Degrees, clockwise.
    Girar(i16),
    Voltear(bool),
    MenuOrganizar,
    Agrupar,
    Desagrupar,
    MenuAlinear,
    Alinear(u8),
    Distribuir(bool),
    Rejilla,
    PaginaNueva,
    Exportar(bool),
}
pub(super) fn ayuda(d: OpD) -> &'static str {
    match d {
        OpD::Herr(k) => match HERRAMIENTAS.get(k as usize) {
            Some(Herr::Elegir) => "Elegir y mover (Esc)",
            Some(Herr::Linea) => "Línea",
            Some(Herr::Flecha) => "Flecha",
            Some(Herr::Conector) => "Conector: une dos formas y las sigue al moverlas",
            Some(Herr::Libre) => "Línea a mano alzada",
            Some(Herr::Rect) => "Rectángulo",
            Some(Herr::Elipse) => "Elipse",
            Some(Herr::Texto) => "Cuadro de texto",
            _ => "",
        },
        OpD::MenuFormas => "Formas básicas",
        OpD::MenuGrosor => "Grosor de la línea",
        OpD::MenuGuion => "Estilo de la línea",
        OpD::MenuPuntas => "Puntas de flecha",
        OpD::MenuGirar => "Girar y voltear",
        OpD::MenuOrganizar => "Agrupar, traer al frente o enviar al fondo",
        OpD::MenuAlinear => "Alinear y distribuir",
        OpD::Rejilla => "Ajustar a la rejilla (y los giros, de 15 en 15 grados)",
        _ => "",
    }
}

/// Drawing state of a view.
#[derive(Default, Debug)]
pub(in crate::interfaz) struct Dibujo {
    pub herr: Herr,
    /// Shape of `FORMAS_DIBUJO` for the shapes tool.
    pub forma: u8,
    /// Snap to the grid, and show it.
    pub rejilla: bool,
    /// Screen pixels per page point; `None` fits the page.
    pub zoom: Option<f32>,
    /// Where the page starts inside the canvas when zoomed, in pixels.
    pub desp: (f32, f32),
}

/// File menu of a drawing, after the new and open entries.
pub(in crate::interfaz) fn archivo_dibujo() -> Vec<barra::Opcion> {
    let od = |d: OpD| Accion::Proyector(Op::Dibujo(d));
    vec![
        raya(),
        op("Guardar", "Ctrl+S", Accion::Guardar),
        op("Guardar como…", "Ctrl+Mayús+S", Accion::GuardarComo),
        op("Exportar a PDF…", "", Accion::ExportarPdf),
        op("Exportar la página como PNG…", "", od(OpD::Exportar(false))),
        op("Exportar la página como SVG…", "", od(OpD::Exportar(true))),
        op("Imprimir…", "Ctrl+P", Accion::Imprimir),
    ]
}
/// Whether a file is an OpenDocument drawing (by its content, or a flat one by its root).
pub(super) fn es_dibujo(ruta: &Path) -> bool {
    !ruta.as_os_str().is_empty() && crate::formatos::odf(ruta) == Some(odf::Tipo::Dibujo)
}

/// A connection site of a shape as drawn: 0 top, 1 left, 2 bottom, 3 right.
pub(in crate::interfaz) fn sitio_forma(f: &FormaVista, k: u8) -> (f32, f32) {
    let [x, y, w, h] = f.caja;
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let p = match k % 4 {
        0 => (cx, y),
        1 => (x, cy),
        2 => (cx, y + h),
        _ => (x + w, cy),
    };
    if f.giro != 0. {
        pintar::girar(p, f, f.giro)
    } else {
        p
    }
}
fn sitio_cercano(f: &FormaVista, p: (f32, f32)) -> u8 {
    (0..4u8).min_by(|a, b| {
        let d = |k| {
            let q = sitio_forma(f, k);
            (q.0 - p.0).hypot(q.1 - p.1)
        };
        d(*a).total_cmp(&d(*b))
    }).unwrap_or(0)
}
/// Ends of a line as drawn: its flips say which corner is the start.
pub(in crate::interfaz) fn extremos(f: &FormaVista) -> [(f32, f32); 2] {
    let [x, y, w, h] = f.caja;
    let (fh, fv) = f.volteo;
    let a = (if fh { x + w } else { x }, if fv { y + h } else { y });
    let b = (if fh { x } else { x + w }, if fv { y } else { y + h });
    [a, b].map(|p| if f.giro != 0. { pintar::girar(p, f, f.giro) } else { p })
}

/// New boxes to align (`modo` 0..6 as in `ALINEAR`) or distribute shapes. With one shape, it
/// aligns to the page.
pub(in crate::interfaz) fn alinear(cajas: &[(u32, [f32; 4])], modo: u8, pagina: (f32, f32)) -> Vec<(u32, [f32; 4])> {
    if cajas.is_empty() {
        return vec![];
    }
    let (x0, y0, x1, y1) = if cajas.len() == 1 {
        (0., 0., pagina.0, pagina.1)
    } else {
        cajas.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, (_, c)| (m.0.min(c[0]), m.1.min(c[1]), m.2.max(c[0] + c[2]), m.3.max(c[1] + c[3])))
    };
    cajas
        .iter()
        .map(|(id, c)| {
            let mut n = *c;
            match modo {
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
/// Equal gaps between shapes, keeping the first and the last where they are.
pub(in crate::interfaz) fn distribuir(cajas: &[(u32, [f32; 4])], horizontal: bool) -> Vec<(u32, [f32; 4])> {
    if cajas.len() < 3 {
        return vec![];
    }
    let (a, l) = if horizontal { (0, 2) } else { (1, 3) };
    let mut v = cajas.to_vec();
    v.sort_by(|p, q| (p.1[a] + p.1[l] / 2.).total_cmp(&(q.1[a] + q.1[l] / 2.)));
    let ini = v[0].1[a];
    let fin = v[v.len() - 1].1[a] + v[v.len() - 1].1[l];
    let ocupado: f32 = v.iter().map(|c| c.1[l]).sum();
    let hueco = (fin - ini - ocupado) / (v.len() - 1) as f32;
    let mut pos = ini;
    for c in &mut v {
        c.1[a] = pos;
        pos += c.1[l] + hueco;
    }
    v
}
fn redondear(v: f32) -> f32 {
    (v / REJILLA).round() * REJILLA
}

impl VistaLaminas {
    pub(in crate::interfaz) fn poner_dibujo(&mut self, d: Option<Box<Dibujo>>) {
        self.sin_notas |= d.is_some();
        self.dib = d;
    }
    pub(in crate::interfaz) fn es_dibujo(&self) -> bool {
        self.dib.is_some()
    }
    /// The drawing tool in use, if it is not the selection one.
    pub(super) fn herramienta(&self) -> Option<Herr> {
        self.dib.as_ref().map(|d| d.herr).filter(|h| *h != Herr::Elegir)
    }
    /// Zoom over the fitted page: scale and where the page goes in the canvas.
    pub(super) fn encuadrar(&mut self) {
        let (sw, sh) = self.medidas();
        let Some(d) = &mut self.dib else { return };
        let Some(z) = d.zoom else { return };
        let l = self.sitio.lienzo;
        let eje = |lo: f32, ancho: f32, tam: f32, desp: &mut f32| {
            if tam + 40. <= ancho {
                lo + ((ancho - tam) / 2.).round()
            } else {
                *desp = desp.clamp(ancho - tam - 20., 20.);
                lo + desp.round()
            }
        };
        let (mut dx, mut dy) = d.desp;
        let ox = eje(l[0], l[2], sw * z, &mut dx);
        let oy = eje(l[1], l[3], sh * z, &mut dy);
        d.desp = (dx, dy);
        (self.sitio.k, self.sitio.ox, self.sitio.oy) = (z, ox, oy);
    }
    /// Zoom in (`d` > 0), out (< 0) or fit the page (0), keeping the point under the mouse.
    pub(in crate::interfaz) fn acercar(&mut self, d: i32, raton: (f32, f32)) {
        let s = self.sitio;
        let Some(dib) = &mut self.dib else { return };
        let z = dib.zoom.unwrap_or(s.k);
        let nuevo = match d {
            0 => {
                dib.zoom = None;
                return;
            }
            d if d > 0 => ZOOMS.iter().copied().find(|p| *p > z * 1.01).unwrap_or(ZOOMS[ZOOMS.len() - 1]),
            _ => ZOOMS.iter().rev().copied().find(|p| *p < z * 0.99).unwrap_or(ZOOMS[0]),
        };
        let m = if dentro(s.lienzo, raton.0, raton.1) { raton } else { (s.lienzo[0] + s.lienzo[2] / 2., s.lienzo[1] + s.lienzo[3] / 2.) };
        let p = ((m.0 - s.ox) / s.k.max(0.01), (m.1 - s.oy) / s.k.max(0.01));
        dib.desp = (m.0 - s.lienzo[0] - p.0 * nuevo, m.1 - s.lienzo[1] - p.1 * nuevo);
        dib.zoom = Some(nuevo);
    }
    /// Scrolls a zoomed page. Without zoom it says no, and the wheel changes page.
    pub(super) fn desplazar_dibujo(&mut self, dx: f32, dy: f32) -> bool {
        match self.dib.as_mut().filter(|d| d.zoom.is_some()) {
            Some(d) => {
                d.desp = (d.desp.0 - dx, d.desp.1 - dy);
                true
            }
            None => false,
        }
    }
    fn rejilla(&self) -> bool {
        self.dib.as_ref().is_some_and(|d| d.rejilla)
    }
    pub(super) fn ajustar(&self, p: (f32, f32)) -> (f32, f32) {
        if self.rejilla() {
            (redondear(p.0), redondear(p.1))
        } else {
            p
        }
    }
    /// Move that leaves the top-left corner of `caja` on the grid.
    pub(super) fn ajustar_delta(&self, caja: Option<[f32; 4]>, d: (f32, f32)) -> (f32, f32) {
        match caja.filter(|_| self.rejilla()) {
            Some(c) => (redondear(c[0] + d.0) - c[0], redondear(c[1] + d.1) - c[1]),
            None => d,
        }
    }
    /// The edges a handle moves, on the grid.
    pub(super) fn ajustar_caja(&self, c: [f32; 4], asa: u8) -> [f32; 4] {
        if !self.rejilla() {
            return c;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (c[0], c[1], c[0] + c[2], c[1] + c[3]);
        if matches!(asa, 0 | 6 | 7) {
            x0 = redondear(x0);
        }
        if matches!(asa, 2..=4) {
            x1 = redondear(x1);
        }
        if matches!(asa, 0..=2) {
            y0 = redondear(y0);
        }
        if matches!(asa, 4..=6) {
            y1 = redondear(y1);
        }
        [x0, y0, (x1 - x0).max(1.), (y1 - y0).max(1.)]
    }
    /// Rotation handle of the selected shape, on the screen.
    fn asa_giro(&self) -> Option<(u32, (f32, f32))> {
        if self.sel.len() != 1 || self.texto.is_some() || self.dib.is_none() {
            return None;
        }
        let f = self.forma(self.sel[0]).filter(|f| !f.linea)?;
        let [x, y, w, _] = f.caja;
        let arriba = self.a_pantalla(Some(f), (x + w / 2., y));
        let centro = self.a_pantalla(Some(f), (x + w / 2., y + f.caja[3] / 2.));
        let (dx, dy) = (arriba.0 - centro.0, arriba.1 - centro.1);
        let l = dx.hypot(dy).max(0.01);
        Some((f.id, (arriba.0 + dx / l * GIRO_ASA, arriba.1 + dy / l * GIRO_ASA)))
    }
    /// Line ends of the selected line, on the screen.
    pub(in crate::interfaz) fn extremos_pantalla(&self, f: &FormaVista) -> [(f32, f32); 2] {
        let s = self.sitio;
        extremos(f).map(|p| (s.ox + p.0 * s.k, s.oy + p.1 * s.k))
    }
    /// What starts a drag at a screen point: the rotation handle or a line end.
    pub(super) fn agarre_en(&self, x: f32, y: f32) -> Option<Gesto> {
        if let Some((id, p)) = self.asa_giro() {
            if (p.0 - x).hypot(p.1 - y) <= 7. {
                let f = self.forma(id)?;
                let c = (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.);
                let (sx, sy) = self.a_diapo(x, y);
                let a0 = (sy - c.1).atan2(sx - c.0).to_degrees();
                return Some(Gesto::Girar { id, centro: c, a0, giro0: f.giro, giro: f.giro });
            }
        }
        if self.sel.len() != 1 || self.texto.is_some() {
            return None;
        }
        let f = self.forma(self.sel[0]).filter(|f| f.linea)?;
        let e = self.extremos_pantalla(f);
        let k = e.iter().position(|p| (p.0 - x).abs() <= 6. && (p.1 - y).abs() <= 6.)?;
        let fin = extremos(f);
        Some(Gesto::Extremo { id: f.id, k: k as u8, otro: fin[1 - k], punto: fin[k] })
    }
    /// Shape under a point other than `salvo`, to glue a connector end to.
    fn forma_para_unir(&self, p: (f32, f32), salvo: Option<u32>) -> Option<&FormaVista> {
        let tol = 6. / self.sitio.k.max(0.01);
        self.formas().iter().rev().filter(|f| Some(f.id) != salvo && !f.linea).find(|f| {
            let q = if f.giro != 0. { pintar::girar(p, f, -f.giro) } else { p };
            let [x, y, w, h] = f.caja;
            q.0 >= x - tol && q.0 <= x + w + tol && q.1 >= y - tol && q.1 <= y + h + tol
        })
    }
    fn union_en(&self, p: (f32, f32), salvo: Option<u32>) -> Option<(Union, (f32, f32))> {
        let f = self.forma_para_unir(p, salvo)?;
        let k = sitio_cercano(f, p);
        Some((Union { forma: f.id, sitio: k }, sitio_forma(f, k)))
    }
    /// Marks of the drawing tools: grid, rotation handle and what is being drawn.
    pub(super) fn capa_dibujo(&self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(d) = &self.dib else { return };
        let s = self.sitio;
        let p = |q: (f32, f32)| (s.ox + q.0 * s.k, s.oy + q.1 * s.k);
        if d.rejilla {
            // Only the visible part, and never denser than one dot every 8 pixels.
            let (sw, sh) = self.medidas();
            let paso = REJILLA * (8. / (REJILLA * s.k)).max(1.).ceil();
            let l = s.lienzo;
            let (i0, i1) = (((l[0] - s.ox) / s.k / paso).floor().max(0.) as i32, ((l[0] + l[2] - s.ox) / s.k / paso).ceil().min(sw / paso) as i32);
            let (j0, j1) = (((l[1] - s.oy) / s.k / paso).floor().max(0.) as i32, ((l[1] + l[3] - s.oy) / s.k / paso).ceil().min(sh / paso) as i32);
            for i in i0..=i1 {
                for j in j0..=j1 {
                    let q = p((i as f32 * paso, j as f32 * paso));
                    o.push(Orden::Rect { x: q.0 - 0.5, y: q.1 - 0.5, w: 1.2, h: 1.2, color: 0x8C939D });
                }
            }
        }
        let linea = |o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32), patron| o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: 1.2, color: t.acento, patron });
        let punto = |o: &mut Vec<Orden>, q: (f32, f32)| {
            o.push(Orden::Rect { x: q.0 - 4., y: q.1 - 4., w: 8., h: 8., color: t.acento });
            o.push(Orden::Rect { x: q.0 - 2.5, y: q.1 - 2.5, w: 5., h: 5., color: 0xFFFFFF });
        };
        let sitios = |o: &mut Vec<Orden>, f: &FormaVista| {
            for k in 0..4 {
                let q = p(sitio_forma(f, k));
                o.push(Orden::Rect { x: q.0 - 3., y: q.1 - 3., w: 6., h: 6., color: 0xD9622B });
            }
        };
        if let Some((_, q)) = self.asa_giro().filter(|_| self.gesto == Gesto::Nada) {
            let f = self.forma(self.sel[0]);
            if let Some(f) = f {
                let arriba = self.a_pantalla(Some(f), (f.caja[0] + f.caja[2] / 2., f.caja[1]));
                linea(o, arriba, q, Patron::Continuo);
            }
            let c: Vec<(f32, f32)> = (0..12).map(|i| (i as f32 / 12. * std::f32::consts::TAU).sin_cos()).map(|(a, b)| (q.0 + 5. * b, q.1 + 5. * a)).collect();
            o.push(Orden::Poligono { puntos: c.clone(), color: t.acento });
            o.push(Orden::Poligono { puntos: c.iter().map(|x| (q.0 + (x.0 - q.0) * 0.55, q.1 + (x.1 - q.1) * 0.55)).collect(), color: 0xFFFFFF });
        }
        match &self.gesto {
            Gesto::Crear { desde, hasta } => {
                let (a, b) = (p(*desde), p(*hasta));
                match d.herr {
                    Herr::Linea | Herr::Flecha | Herr::Conector => {
                        if d.herr == Herr::Conector {
                            for q in [*desde, *hasta] {
                                if let Some(f) = self.forma_para_unir(q, None) {
                                    sitios(o, f);
                                }
                            }
                        }
                        linea(o, a, b, Patron::Continuo);
                    }
                    Herr::Elipse => {
                        let (cx, cy, rx, ry) = ((a.0 + b.0) / 2., (a.1 + b.1) / 2., (b.0 - a.0).abs() / 2., (b.1 - a.1).abs() / 2.);
                        let v: Vec<(f32, f32)> = (0..=48).map(|i| i as f32 / 48. * std::f32::consts::TAU).map(|t| (cx + rx * t.cos(), cy + ry * t.sin())).collect();
                        for w in v.windows(2) {
                            linea(o, w[0], w[1], Patron::Continuo);
                        }
                    }
                    _ => {
                        let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                        o.push(Orden::Velo { x, y, w, h, color: t.acento, alfa: 0.08 });
                        let pat = if d.herr == Herr::Texto { Patron::Rayas } else { Patron::Continuo };
                        for (u, v) in [((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x + w, y + h), (x, y + h)), ((x, y + h), (x, y))] {
                            linea(o, u, v, pat);
                        }
                    }
                }
            }
            Gesto::Libre { puntos } => {
                for w in puntos.windows(2) {
                    linea(o, p(w[0]), p(w[1]), Patron::Continuo);
                }
            }
            Gesto::Girar { id, giro, .. } => {
                if let Some(f) = self.forma(*id) {
                    let mut g = f.clone();
                    g.giro = *giro;
                    let [x, y, w, h] = g.caja;
                    let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|q| self.a_pantalla(Some(&g), *q)).collect();
                    for k in 0..4 {
                        linea(o, c[k], c[(k + 1) % 4], Patron::Rayas);
                    }
                }
            }
            Gesto::Extremo { id, otro, punto: q, .. } => {
                if let Some(f) = self.forma_para_unir(*q, Some(*id)) {
                    sitios(o, f);
                }
                linea(o, p(*otro), p(*q), Patron::Rayas);
                punto(o, p(*q));
            }
            _ => {}
        }
    }
}

impl App {
    pub fn nuevo_dibujo(&mut self) {
        let n = (1..).find(|n| !self.pestanas.iter().any(|p| p.titulo == format!("Dibujo {n}"))).unwrap_or(1);
        let mut v = VistaLaminas::nueva(Editor::dibujo_en_blanco());
        v.poner_dibujo(Some(Box::default()));
        self.anadir_nueva(format!("Dibujo {n}"), Vista::Laminas(Box::new(v)));
    }
    pub(in crate::interfaz) fn es_dibujo_actual(&mut self) -> bool {
        self.laminas().is_some_and(|v| v.es_dibujo())
    }
    /// Shapes the order applies to, with their boxes as drawn.
    fn elegidas(&mut self) -> Vec<(u32, [f32; 4])> {
        let Some(v) = self.laminas() else { return vec![] };
        let ids: Vec<u32> = match &v.texto {
            Some(t) => vec![t.forma],
            None => v.sel.clone(),
        };
        ids.iter().filter_map(|id| v.forma(*id).map(|f| (*id, f.caja))).collect()
    }
    pub(super) fn op_dibujo(&mut self, d: OpD) -> Option<Orden2> {
        let ids: Vec<u32> = self.elegidas().iter().map(|x| x.0).collect();
        let lista = |v: Vec<(String, Accion)>| v.into_iter().map(|(n, a)| op(n, "", a)).collect::<Vec<_>>();
        let od = |d: OpD| Accion::Proyector(Op::Dibujo(d));
        match d {
            OpD::Nuevo => self.nuevo_dibujo(),
            OpD::Herr(k) => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return None;
                }
                let v = self.laminas()?;
                v.dejar_texto();
                let dib = v.dib.as_mut()?;
                dib.herr = HERRAMIENTAS.get(k as usize).copied().unwrap_or_default();
            }
            OpD::MenuFormas => {
                let actual = self.laminas().and_then(|v| v.dib.as_ref().map(|d| d.forma)).unwrap_or(0);
                let v = lista(FORMAS_DIBUJO.iter().enumerate().map(|(k, f)| (format!("{}{}", if k as u8 == actual { "✓ " } else { "     " }, f.0), od(OpD::Forma(k as u8)))).collect());
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Forma(k) => {
                let v = self.laminas()?;
                if let Some(dib) = v.dib.as_mut() {
                    dib.forma = k.min(FORMAS_DIBUJO.len() as u8 - 1);
                    dib.herr = Herr::Forma;
                }
            }
            OpD::MenuGrosor => {
                let v = lista(GROSORES.iter().enumerate().map(|(k, g)| (format!("{} pt", g.to_string().replace('.', ",")), od(OpD::Grosor(k as u8)))).collect());
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Grosor(k) => {
                let g = GROSORES[k as usize % GROSORES.len()];
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_linea(v.actual, &ids, Some(g), None));
            }
            OpD::MenuGuion => {
                let v = lista(GUIONES.iter().enumerate().map(|(k, g)| (g.0.to_string(), od(OpD::Guion(k as u8)))).collect());
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Guion(k) => {
                let g = GUIONES[k as usize % GUIONES.len()].1;
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_linea(v.actual, &ids, None, Some(g)));
            }
            OpD::MenuPuntas => {
                let v = lista(EXTREMOS.iter().enumerate().map(|(k, g)| (g.0.to_string(), od(OpD::Puntas(k as u8)))).collect());
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Puntas(k) => {
                let (_, a, b) = EXTREMOS[k as usize % EXTREMOS.len()];
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_puntas(v.actual, &ids, Some(a), Some(b)));
            }
            OpD::MenuGirar => {
                let v = vec![
                    op("Girar 90° a la derecha", "", od(OpD::Girar(90))),
                    op("Girar 90° a la izquierda", "", od(OpD::Girar(-90))),
                    op("Girar 180°", "", od(OpD::Girar(180))),
                    raya(),
                    op("Voltear horizontalmente", "", od(OpD::Voltear(true))),
                    op("Voltear verticalmente", "", od(OpD::Voltear(false))),
                ];
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Girar(g) => {
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.girar(v.actual, &ids, g as f32, true));
            }
            OpD::Voltear(h) => {
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.voltear(v.actual, &ids, h));
            }
            OpD::MenuOrganizar => {
                let v = vec![
                    op("Agrupar", "", od(OpD::Agrupar)),
                    op("Desagrupar", "", od(OpD::Desagrupar)),
                    raya(),
                    op("Traer al frente", "", Accion::Proyector(Op::Frente(true))),
                    op("Enviar al fondo", "", Accion::Proyector(Op::Frente(false))),
                    raya(),
                    op("Eliminar", "Supr", Accion::Proyector(Op::BorrarFormas)),
                ];
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Agrupar => {
                let cajas = self.elegidas();
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let g = v.editor.as_mut().ok_or("no se puede editar")?.agrupar_formas(v.actual, &cajas)?;
                    v.sel = vec![g];
                    Ok(())
                });
            }
            OpD::Desagrupar => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let i = v.actual;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let mut sueltas = vec![];
                    e.agrupar(|e| {
                        for id in &ids {
                            sueltas.extend(e.desagrupar(i, *id)?);
                        }
                        Ok(())
                    })?;
                    v.sel = sueltas;
                    Ok(())
                });
            }
            OpD::MenuAlinear => {
                let mut v: Vec<barra::Opcion> = ALINEAR.iter().enumerate().map(|(k, n)| op(*n, "", od(OpD::Alinear(k as u8)))).collect();
                v.extend([raya(), op("Distribuir en horizontal", "", od(OpD::Distribuir(true))), op("Distribuir en vertical", "", od(OpD::Distribuir(false)))]);
                self.menu_op(Op::Dibujo(d), v);
            }
            OpD::Alinear(_) | OpD::Distribuir(_) => {
                let cajas = self.elegidas();
                let pagina = self.laminas()?.medidas();
                let nuevas = match d {
                    OpD::Alinear(k) => alinear(&cajas, k, pagina),
                    OpD::Distribuir(h) => distribuir(&cajas, h),
                    _ => vec![],
                };
                if nuevas.is_empty() {
                    self.anotar(if matches!(d, OpD::Distribuir(_)) { "Para distribuir hacen falta tres formas o más" } else { "Elige antes una forma" });
                    return None;
                }
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_cajas(v.actual, &nuevas));
            }
            OpD::Rejilla => {
                if let Some(dib) = self.laminas()?.dib.as_mut() {
                    dib.rejilla = !dib.rejilla;
                }
            }
            OpD::PaginaNueva => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let i = v.editor.as_mut().ok_or("no se puede editar")?.nueva_diapositiva(Some(v.actual), 0)?;
                    v.ir(i)
                });
            }
            OpD::Exportar(svg) => {
                let (num, actual) = self.laminas().map(|v| (v.num(), v.actual))?;
                let p = self.pestanas.get(self.actual)?;
                let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0).to_string();
                let carpeta = p.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
                let n = if num > 1 { format!("{base}-{}", actual + 1) } else { base };
                return Some(Orden2::GuardarComo { id: p.id, nombre: format!("{n}.{}", if svg { "svg" } else { "png" }), carpeta, pdf: false });
            }
        }
        None
    }
    /// Esc drops the drawing tool. Says whether the key was used.
    pub(in crate::interfaz) fn tecla_dibujo(&mut self, k: Tecla) -> bool {
        let Some(v) = self.laminas() else { return false };
        if k != Tecla::Esc || v.herramienta().is_none() {
            return false;
        }
        if let Some(d) = v.dib.as_mut() {
            d.herr = Herr::Elegir;
        }
        v.gesto = Gesto::Nada;
        true
    }
    /// Press with a drawing tool.
    pub(super) fn pulsar_herramienta(&mut self, sx: f32, sy: f32) {
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return };
        v.dejar_texto();
        v.sel.clear();
        let p = v.ajustar((sx, sy));
        v.gesto = match v.herramienta() {
            Some(Herr::Libre) => Gesto::Libre { puntos: vec![(sx, sy)] },
            Some(_) => Gesto::Crear { desde: p, hasta: p },
            None => Gesto::Nada,
        };
    }
    /// Drag of the drawing gestures.
    pub(super) fn arrastrar_dibujo(&mut self, sx: f32, sy: f32) -> Cursor {
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return Cursor::Flecha };
        let rejilla = v.rejilla();
        let k = v.sitio.k.max(0.01);
        let p = v.ajustar((sx, sy));
        match &mut v.gesto {
            Gesto::Crear { hasta, .. } => *hasta = p,
            Gesto::Libre { puntos } => {
                let u = puntos.last().copied().unwrap_or((sx, sy));
                if (u.0 - sx).hypot(u.1 - sy) * k >= 2. && puntos.len() < 20_000 {
                    puntos.push((sx, sy));
                }
            }
            Gesto::Girar { centro, a0, giro0, giro, .. } => {
                let a = (sy - centro.1).atan2(sx - centro.0).to_degrees();
                let g = (*giro0 + a - *a0).rem_euclid(360.);
                *giro = if rejilla { ((g / 15.).round() * 15.).rem_euclid(360.) } else { (g * 10.).round() / 10. };
            }
            Gesto::Extremo { punto, .. } => *punto = p,
            _ => {}
        }
        Cursor::Cruz
    }
    /// Release of the drawing gestures.
    pub(super) fn soltar_dibujo(&mut self, g: Gesto) {
        let Some(v) = self.laminas() else { return };
        let k = v.sitio.k.max(0.01);
        let herr = v.herramienta().unwrap_or_default();
        let forma = v.dib.as_ref().map_or(0, |d| d.forma) as usize;
        match g {
            Gesto::Crear { desde, hasta } => {
                let corto = (hasta.0 - desde.0).hypot(hasta.1 - desde.1) * k < 4.;
                let lineal = matches!(herr, Herr::Linea | Herr::Flecha | Herr::Conector);
                // A click without dragging leaves a shape of a usual size.
                let hasta = if !corto {
                    hasta
                } else if lineal {
                    (desde.0 + 100., desde.1)
                } else if herr == Herr::Texto {
                    (desde.0 + 200., desde.1 + 30.)
                } else {
                    (desde.0 + 100., desde.1 + 70.)
                };
                let caja = [desde.0.min(hasta.0), desde.1.min(hasta.1), (hasta.0 - desde.0).abs().max(1.), (hasta.1 - desde.1).abs().max(1.)];
                let mut uniones = [None, None];
                let (mut a, mut b) = (desde, hasta);
                if herr == Herr::Conector {
                    if let Some((u, q)) = v.union_en(desde, None) {
                        (uniones[0], a) = (Some(u), q);
                    }
                    if let Some((u, q)) = v.union_en(hasta, None).filter(|x| Some(x.0.forma) != uniones[0].map(|u| u.forma)) {
                        (uniones[1], b) = (Some(u), q);
                    }
                }
                let texto = herr == Herr::Texto;
                self.en_laminas(|v, _| {
                    let i = v.actual;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let id = match herr {
                        Herr::Linea => e.insertar_linea(i, a, b, ["none", "none"], [None, None])?,
                        Herr::Flecha | Herr::Conector => e.insertar_linea(i, a, b, ["none", "triangle"], uniones)?,
                        Herr::Rect => e.insertar_geometria(i, "Rectángulo", "rect", caja)?,
                        Herr::Elipse => e.insertar_geometria(i, "Elipse", "ellipse", caja)?,
                        Herr::Forma => {
                            let (n, g) = FORMAS_DIBUJO[forma.min(FORMAS_DIBUJO.len() - 1)];
                            e.insertar_geometria(i, n, g, caja)?
                        }
                        Herr::Texto => e.insertar_cuadro(i, caja)?,
                        _ => return Ok(()),
                    };
                    v.sel = vec![id];
                    if texto {
                        v.texto = Some(EnTexto { forma: id, cuerpo: 0, cur: PosT::default(), ancla: PosT::default(), pendiente: vec![], x: None });
                    }
                    Ok(())
                });
                let fuentes = &mut self.fuentes;
                if let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    // Like Draw: one shape per tool pick.
                    if let Some(d) = v.dib.as_mut() {
                        d.herr = Herr::Elegir;
                    }
                    if texto {
                        v.asegurar(fuentes);
                        if let Some(t) = v.texto.clone() {
                            let c = v.forma(t.forma).and_then(|f| f.texto.as_ref()).map_or(0, |x| x.cuerpo);
                            if let Some(x) = &mut v.texto {
                                x.cuerpo = c;
                            }
                        }
                    }
                }
            }
            Gesto::Libre { puntos } => {
                if puntos.len() < 2 {
                    return;
                }
                // Closed if it ends near where it started.
                let (a, b) = (puntos[0], puntos[puntos.len() - 1]);
                let cerrado = puntos.len() > 3 && (a.0 - b.0).hypot(a.1 - b.1) * k < 10.;
                let puntos = simplificar(&puntos, 0.6 / k);
                self.en_laminas(|v, _| {
                    let id = v.editor.as_mut().ok_or("no se puede editar")?.insertar_trazo_libre(v.actual, &puntos, cerrado)?;
                    v.sel = vec![id];
                    Ok(())
                });
                if let Some(d) = self.laminas().and_then(|v| v.dib.as_mut()) {
                    d.herr = Herr::Elegir;
                }
            }
            Gesto::Girar { id, giro, giro0, .. } if giro != giro0 => {
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.girar(v.actual, &[id], giro, false));
            }
            Gesto::Extremo { id, k: lado, otro, punto } => {
                let i = v.actual;
                let antes = v.editor.as_mut().map(|e| e.uniones(i, id)).unwrap_or_default();
                let conector = antes.iter().any(Option::is_some);
                let mut uniones = antes;
                let mut punto = punto;
                uniones[lado as usize] = None;
                if conector {
                    if let Some((u, q)) = v.union_en(punto, Some(id)) {
                        (uniones[lado as usize], punto) = (Some(u), q);
                    }
                }
                let (a, b) = if lado == 0 { (punto, otro) } else { (otro, punto) };
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_extremos(v.actual, id, a, b, uniones));
            }
            _ => {}
        }
    }
    /// Page as PNG (150 dpi) or SVG: a copy, the drawing stays as it was.
    pub(in crate::interfaz) fn exportar_imagen(&mut self, ruta: &Path, svg: bool) -> Option<Orden2> {
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return None };
        let i = v.actual;
        let r = (|| -> Result<Vec<u8>, String> {
            let pag = v.pagina(i, f).ok_or("la página no se puede dibujar")?;
            if svg {
                return Ok(super::svg::de_pagina(&pag).into_bytes());
            }
            let k = 150. / 72.;
            let (w, h) = ((pag.ancho * k).round() as usize, (pag.alto * k).round() as usize);
            let m = Mapa::de(&pag, w, h, 0xFFFFFF, &mut self.pintor);
            let rgb: Vec<u8> = m.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            let mut b = vec![];
            let e = image::codecs::png::PngEncoder::new(&mut b);
            image::ImageEncoder::write_image(e, &rgb, m.w as u32, m.h as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
            Ok(b)
        })();
        let p = self.pestanas.get_mut(self.actual)?;
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
        p.nota = Some(match r.and_then(|b| ooxml::guardar_atomico(ruta, &b).map_err(|e| e.to_string())) {
            Ok(()) => format!("Exportada la página {} a {nombre}", i + 1),
            Err(e) => format!("No se ha exportado: {e}"),
        });
        None
    }
    /// Right-click menu of a drawing.
    pub(super) fn menu_dibujo(&mut self, x: f32, y: f32) {
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return };
        v.asegurar(f);
        let s = v.sitio;
        let od = |d: OpD| Accion::Proyector(Op::Dibujo(d));
        let mut o = vec![];
        if dentro(s.panel, x, y) {
            if let Some(i) = v.mini_en(x, y) {
                let _ = v.ir(i);
                v.foco_panel = true;
                o.extend([op("Página nueva", "Ctrl+M", od(OpD::PaginaNueva)), op("Duplicar página", "Ctrl+D", Accion::Proyector(Op::Duplicar)), op("Eliminar página", "Supr", Accion::Proyector(Op::Eliminar))]);
            }
        } else {
            v.foco_panel = false;
            let (sx, sy) = v.a_diapo(x, y);
            match v.forma_en(sx, sy) {
                Some(id) => {
                    if !v.sel.contains(&id) && v.texto.as_ref().is_none_or(|t| t.forma != id) {
                        v.dejar_texto();
                        v.sel = vec![id];
                    }
                    let varias = v.sel.len() > 1;
                    o.extend([op("Cortar", "Ctrl+X", Accion::Cortar), op("Copiar", "Ctrl+C", Accion::Copiar), op("Pegar", "Ctrl+V", Accion::Pegar), raya()]);
                    o.push(if varias { op("Agrupar", "", od(OpD::Agrupar)) } else { op("Desagrupar", "", od(OpD::Desagrupar)) });
                    o.extend([op("Girar 90° a la derecha", "", od(OpD::Girar(90))), op("Voltear horizontalmente", "", od(OpD::Voltear(true))), op("Alinear…", "", od(OpD::MenuAlinear)), raya()]);
                    o.extend([op("Traer al frente", "", Accion::Proyector(Op::Frente(true))), op("Enviar al fondo", "", Accion::Proyector(Op::Frente(false))), op("Eliminar", "Supr", Accion::Proyector(Op::BorrarFormas))]);
                }
                None => {
                    v.dejar_texto();
                    v.sel.clear();
                    let rejilla = v.rejilla();
                    o.extend([op("Pegar", "Ctrl+V", Accion::Pegar), op("Seleccionar todo", "Ctrl+A", Accion::Todo), raya(), op("Página nueva", "Ctrl+M", od(OpD::PaginaNueva)), op(if rejilla { "✓ Ajustar a la rejilla" } else { "Ajustar a la rejilla" }, "", od(OpD::Rejilla)), op("Ver la página entera", "Ctrl+0", Accion::Zoom(0))]);
                }
            }
        }
        if !o.is_empty() {
            self.pos_menu = (x, y);
            self.abrir_menu(x, y, o);
        }
    }
    /// Toolbar of the drawings.
    pub(in crate::interfaz) fn barra_dibujo(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        use barra::Icono;
        let y = ALTO_PEST + ALTO_BARRA;
        let alto = barra::ALTO_FORMATO;
        o.push(Orden::Rect { x: 0., y, w: aw, h: alto, color: t.barra });
        o.push(Orden::Rect { x: 0., y: y + alto - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
        let Some(v) = self.laminas() else { return };
        let e = v.aspecto();
        let (herr, rejilla) = v.dib.as_ref().map_or((Herr::Elegir, false), |d| (d.herr, d.rejilla));
        let m = y + alto / 2.;
        enum B {
            I(Icono, Accion),
            H(Herr),
            D(&'static str, bool, Accion),
            L(String, f32, Accion),
            Raya,
        }
        use B::*;
        let od = |d: OpD| Accion::Proyector(Op::Dibujo(d));
        let mut v = vec![I(Icono::Deshacer, Accion::Deshacer), I(Icono::Rehacer, Accion::Rehacer), Raya];
        v.extend(HERRAMIENTAS.iter().map(|h| H(*h)));
        v.extend([
            L("Formas".into(), 74., od(OpD::MenuFormas)),
            D("img", false, Accion::Imagen),
            Raya,
            I(Icono::Relleno(None), Accion::MenuColor(true)),
            D("color", false, Accion::Proyector(Op::MenuContorno)),
            L("Grosor".into(), 70., od(OpD::MenuGrosor)),
            L("Trazo".into(), 62., od(OpD::MenuGuion)),
            L("Puntas".into(), 68., od(OpD::MenuPuntas)),
            Raya,
            L("Girar".into(), 60., od(OpD::MenuGirar)),
            L("Organizar".into(), 88., od(OpD::MenuOrganizar)),
            L("Alinear".into(), 72., od(OpD::MenuAlinear)),
            Raya,
            D("rejilla", rejilla, od(OpD::Rejilla)),
            Raya,
            D("N", e.negrita, Accion::Negrita),
            D("K", e.cursiva, Accion::Cursiva),
            D("S", e.subrayado, Accion::Subrayado),
            I(Icono::Letra(e.color), Accion::MenuColor(false)),
            L(e.fuente.clone(), 104., Accion::MenuFuentes),
        ]);
        let mut x = 6.;
        for b in v {
            if x > aw - 30. {
                break;
            }
            let (c, a) = match b {
                Raya => {
                    o.push(Orden::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: alto - 16., color: t.linea });
                    x += 7.;
                    continue;
                }
                I(i, a) => {
                    let c = self.casilla(o, x, 28., false, a, t);
                    let gris = a == Accion::Deshacer && !e.puede.0 || a == Accion::Rehacer && !e.puede.1;
                    self.icono(o, i, c[0] + 14., m, if gris { t.linea } else { t.texto }, t);
                    x += 29.;
                    (c, a)
                }
                H(h) => {
                    let k = HERRAMIENTAS.iter().position(|x| *x == h).unwrap_or(0) as u8;
                    let a = od(OpD::Herr(k));
                    let c = self.casilla(o, x, 28., herr == h, a, t);
                    icono_herr(o, h, c[0] + 14., m, t.texto);
                    x += 29.;
                    (c, a)
                }
                D(s, activo, a) => {
                    let w = if matches!(s, "N" | "K" | "S") { 26. } else { 28. };
                    let c = self.casilla(o, x, w, activo, a, t);
                    let (cx, cy) = (c[0] + w / 2., m);
                    match s {
                        "img" => {
                            o.extend(dibujo::marco(cx - 7., cy - 6., 14., 12., 1.3, t.texto));
                            o.push(Orden::Poligono { puntos: vec![(cx - 6., cy + 5.), (cx - 1., cy - 1.), (cx + 2., cy + 2.), (cx + 4., cy), (cx + 6., cy + 5.)], color: t.texto });
                        }
                        "color" => {
                            o.extend(dibujo::marco(cx - 6., cy - 7., 12., 10., 1.6, t.texto));
                            o.push(Orden::Rect { x: cx - 7., y: cy + 5., w: 14., h: 3., color: 0x2F6FB3 });
                        }
                        "rejilla" => {
                            for i in 0..4 {
                                for j in 0..4 {
                                    o.push(Orden::Rect { x: cx - 6. + i as f32 * 4., y: cy - 6. + j as f32 * 4., w: 1.6, h: 1.6, color: t.texto });
                                }
                            }
                        }
                        "N" | "K" => {
                            let cara = self.fuentes.buscar("Carlito", s == "N", s == "K");
                            let forma = self.fuentes.formar(&cara, s);
                            o.push(Orden::Texto { x: cx - forma.ancho * 7.5, y: cy + 5., tam: 15., color: t.texto, forma, giro: 0. });
                        }
                        _ => {
                            self.rotulo(o, s, cx, cy, 15., t.texto, true);
                        }
                    }
                    x += w + 1.;
                    (c, a)
                }
                L(s, w, a) => {
                    let c = self.casilla(o, x, w, a == od(OpD::MenuFormas) && herr == Herr::Forma, a, t);
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1. / self.e, t.linea));
                    self.recortado(o, &s, x + 6., m, w - 20., TAM, t.texto);
                    let fx = x + w - 9.;
                    for (a0, b0) in [((fx - 3., m - 1.5), (fx, m + 1.5)), ((fx, m + 1.5), (fx + 3., m - 1.5))] {
                        o.push(Orden::Linea { x0: a0.0, y0: a0.1, x1: b0.0, y1: b0.1, grosor: 1.3, color: t.tenue, patron: Patron::Continuo });
                    }
                    x += w + 2.;
                    (c, a)
                }
            };
            if let Accion::Proyector(op) = a {
                if dentro(c, self.raton.0, self.raton.1) {
                    let s = ayuda_op(op);
                    if !s.is_empty() {
                        self.ayuda = Some((s, c[0], c[1] + c[3]));
                    }
                }
            }
        }
    }
}

/// Icon of a tool, centred on (x, y).
fn icono_herr(o: &mut Vec<Orden>, h: Herr, x: f32, y: f32, c: u32) {
    let l = |o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32)| o.push(Orden::Linea { x0: x + a.0, y0: y + a.1, x1: x + b.0, y1: y + b.1, grosor: 1.4, color: c, patron: Patron::Continuo });
    match h {
        Herr::Elegir => o.push(Orden::Poligono { puntos: [(-4., -7.), (-4., 6.), (-1., 3.), (2., 8.), (4., 7.), (1., 2.), (5., 2.)].iter().map(|p| (x + p.0, y + p.1)).collect(), color: c }),
        Herr::Linea => l(o, (-7., 6.), (7., -6.)),
        Herr::Flecha => {
            l(o, (-7., 6.), (6., -5.));
            o.push(Orden::Poligono { puntos: [(7., -7.), (1., -5.), (5., -1.)].iter().map(|p| (x + p.0, y + p.1)).collect(), color: c });
        }
        Herr::Conector => {
            o.extend(dibujo::marco(x - 8., y + 2., 6., 5., 1.3, c));
            o.extend(dibujo::marco(x + 2., y - 7., 6., 5., 1.3, c));
            l(o, (-5., 2.), (-5., -4.5));
            l(o, (-5., -4.5), (2., -4.5));
        }
        Herr::Libre => {
            let v: Vec<(f32, f32)> = (0..=12).map(|i| i as f32 / 12.).map(|t| (-7. + 14. * t, 4. * (t * 9.).sin() - 1.)).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Rect => o.extend(dibujo::marco(x - 7., y - 5., 14., 10., 1.4, c)),
        Herr::Elipse => {
            let v: Vec<(f32, f32)> = (0..=20).map(|i| i as f32 / 20. * std::f32::consts::TAU).map(|t| (7.5 * t.cos(), 5.5 * t.sin())).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Forma => {
            let v: Vec<(f32, f32)> = (0..=10).map(|i| {
                let a = (i as f32 * 36. - 90.).to_radians();
                let r = if i % 2 == 0 { 7.5 } else { 3.2 };
                (r * a.cos(), r * a.sin() + 0.8)
            }).collect();
            for w in v.windows(2) {
                l(o, w[0], w[1]);
            }
        }
        Herr::Texto => {
            l(o, (-6., -6.), (6., -6.));
            l(o, (0., -6.), (0., 7.));
            l(o, (-2.5, 7.), (2.5, 7.));
        }
    }
}

/// Drops points that add nothing to a freehand line (Ramer-Douglas-Peucker).
pub(in crate::interfaz) fn simplificar(v: &[(f32, f32)], tol: f32) -> Vec<(f32, f32)> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let mut guardar = vec![false; v.len()];
    guardar[0] = true;
    guardar[v.len() - 1] = true;
    let mut pila = vec![(0, v.len() - 1)];
    while let Some((a, b)) = pila.pop() {
        let (p, q) = (v[a], v[b]);
        let l = (q.0 - p.0).hypot(q.1 - p.1);
        let lejos = |r: (f32, f32)| if l < 1e-6 { (r.0 - p.0).hypot(r.1 - p.1) } else { ((q.0 - p.0) * (p.1 - r.1) - (p.0 - r.0) * (q.1 - p.1)).abs() / l };
        let Some((k, d)) = (a + 1..b).map(|k| (k, lejos(v[k]))).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if d > tol {
            guardar[k] = true;
            pila.push((a, k));
            pila.push((k, b));
        }
    }
    v.iter().zip(guardar).filter(|x| x.1).map(|x| *x.0).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn alinear_y_distribuir() {
        let c = [(1, [10., 10., 20., 20.]), (2, [50., 30., 10., 40.]), (3, [100., 0., 30., 10.])];
        let a = alinear(&c, 0, (500., 400.));
        assert!(a.iter().all(|x| x.1[0] == 10.));
        let a = alinear(&c, 2, (500., 400.));
        assert!(a.iter().all(|x| x.1[0] + x.1[2] == 130.));
        let a = alinear(&c, 4, (500., 400.));
        assert!(a.iter().all(|x| x.1[1] + x.1[3] / 2. == 35.));
        // One shape goes to the page.
        assert_eq!(alinear(&c[..1], 1, (500., 400.))[0].1, [240., 10., 20., 20.]);
        let d = distribuir(&c, true);
        let gaps: Vec<f32> = d.windows(2).map(|w| w[1].1[0] - (w[0].1[0] + w[0].1[2])).collect();
        assert!((gaps[0] - gaps[1]).abs() < 1e-4 && d[0].1[0] == 10. && d[2].1[0] == 100.);
        assert!(distribuir(&c[..2], false).is_empty());
    }
    #[test]
    fn mano_alzada_sin_puntos_de_mas() {
        let v: Vec<(f32, f32)> = (0..100).map(|i| (i as f32, 0.)).chain((0..50).map(|i| (99., i as f32))).collect();
        let s = simplificar(&v, 0.5);
        assert_eq!(s, vec![(0., 0.), (99., 0.), (99., 49.)]);
    }
    #[test]
    fn extremos_y_sitios_de_una_forma() {
        let f = FormaVista { caja: [10., 20., 100., 50.], volteo: (true, false), linea: true, ..Default::default() };
        assert_eq!(extremos(&f), [(110., 20.), (10., 70.)]);
        let r = FormaVista { caja: [0., 0., 100., 50.], giro: 90., ..Default::default() };
        let p = sitio_forma(&r, 0);
        assert!((p.0 - 75.).abs() < 1e-3 && (p.1 - 25.).abs() < 1e-3, "{p:?}");
        assert_eq!(sitio_cercano(&FormaVista { caja: [0., 0., 10., 10.], ..Default::default() }, (100., 5.)), 3);
    }
}
