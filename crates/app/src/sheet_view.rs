//! View of an Excel workbook: only what is visible is prepared.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use crate::texto::{componer, Tramo};
use crate::{dentro, Caja, Tema};
use dibujo::{marco, Fuentes, Lienzo, Orden, Patron, Pintor};
use hoja::estilos::{AlinH, AlinV, Lado, Trazo};
use hoja::{letras, Ancla, Celda, Contenido, Eje, Hoja, Intensidad, Libro, Punto, Rango, Tipo, MAX_COLS, MAX_FILAS};
use ooxml::tema::mezclar;
use std::sync::Arc;

mod adornos;
pub mod ortografia;
mod split;

#[derive(Clone, Debug)]
struct Estado {
    /// Scroll offset of the scrolling area, in sheet pixels.
    x: f64,
    y: f64,
    ancla: (u32, u32),
    cur: (u32, u32),
    zoom: f32,
    /// Scroll of the left and top panes of a split window, in sheet pixels.
    sx: f64,
    sy: f64,
}
pub struct VistaHoja {
    pub libro: Libro,
    pub idx: usize,
    est: Vec<Estado>,
    pub hallazgos: Vec<(u32, u32)>,
    pub cual: usize,
    area: Caja,
    e: f32,
    /// Charts already prepared, by sheet, number and size.
    graficos: HashMap<(usize, usize), (f32, f32, Vec<Orden>)>,
    /// Conditional formatting already computed for the current sheet.
    efectos: Efectos,
    /// Some conditional formatting is still to be computed: a repaint is needed.
    pub incompleto: bool,
    /// Ranges marked with a dashed outline: what was copied and the reference being typed.
    pub marcas: Vec<(Rango, u32)>,
    /// How far the fill would reach while dragging.
    pub relleno: Option<Rango>,
    /// Charts keep their data separately: after an edit they are rebuilt from the cells' data.
    editado: bool,
    /// Painted for paper: no selection, no grid and no hurry.
    papel: bool,
    /// Filter buttons in view, with their column.
    pub botones: Vec<(Caja, u32)>,
    /// Outline buttons in view.
    pub botones_esquema: Vec<(Caja, BotonEsquema)>,
    /// Images and charts in view.
    cajas: Vec<(Caja, usize)>,
    /// The selected one.
    pub elegido: Option<usize>,
    /// Where it would land when released.
    pub fantasma: Option<Caja>,
    /// Dependency graph built in the background once read, for the editor.
    pub grafo: Option<hoja::recalculo::GrafoEnCurso>,
    /// Read entirely: start that graph at the first frame (not when only exporting a PDF).
    pub preparar_grafo: bool,
    /// Spelling of the visible text cells.
    pub orto: ortografia::ErratasHoja,
    /// Split position while its line is being dragged, before it is applied.
    pub division_tmp: Option<(f32, f32)>,
}
/// Side of an object's resize handle.
const TIRADOR: f32 = 9.;
mod papel;
mod esquema;
pub use esquema::BotonEsquema;
type Efectos = HashMap<(u32, u32), Option<hoja::condicional::Efecto>>;
type Tramos = Vec<(u32, f64, f64)>;

/// Visible rows or columns: index, position and size in sheet pixels.
fn visibles(e: &Eje, desde: f64, largo: f64, tope: u32) -> Tramos {
    let mut v = vec![];
    if largo <= 0. {
        return v;
    }
    let mut i = e.indice(desde, tope);
    while i < tope && v.len() < 5000 {
        let p = e.pos(i);
        if p >= desde + largo {
            break;
        }
        let t = e.tam(i);
        if t > 0. {
            v.push((i, p, t));
            i += 1;
        } else {
            // Skips hidden runs in one go.
            let j = e.indice(p, tope);
            if j <= i {
                i += 1;
                if e.tam(i.min(tope - 1)) == 0. && e.pos(tope) <= p {
                    break;
                }
            } else {
                i = j;
            }
        }
    }
    v
}

struct Geo {
    cab: (f32, f32),
    fijas: (u32, u32),
    /// On-screen size of the frozen area.
    fijo: (f32, f32),
    z: f32,
    /// Outline margin beside the row headers and above the column headers.
    margen: (f32, f32),
    /// Sheet position where the left and top panes start: 0 when frozen, their own
    /// scroll in a split window.
    ini: (f64, f64),
    /// Rows and columns the top and left panes can show: the frozen ones, or all.
    tope: (u32, u32),
}

impl VistaHoja {
    pub fn nueva(libro: Libro) -> Self {
        let est = libro.hojas.iter().map(|h| Estado { x: 0., y: 0., ancla: (0, 0), cur: (0, 0), zoom: h.zoom.clamp(0.25, 4.), sx: 0., sy: 0. }).collect();
        let mut idx = libro.activa.min(libro.hojas.len().saturating_sub(1));
        if libro.hojas.get(idx).is_some_and(|h| h.oculta) {
            idx = libro.hojas.iter().position(|h| !h.oculta).unwrap_or(idx);
        }
        let mut v = VistaHoja { libro, idx, est, hallazgos: vec![], cual: 0, area: [0.; 4], e: 1., graficos: HashMap::new(), efectos: Default::default(), incompleto: false, marcas: vec![], relleno: None, editado: false, papel: false, botones: vec![], botones_esquema: vec![], cajas: vec![], elegido: None, fantasma: None, grafo: None, preparar_grafo: false, orto: Default::default(), division_tmp: None };
        for i in 0..v.est.len() {
            v.empezar(i);
        }
        v
    }
    /// Positions the sheet where it was saved, if its data is already there.
    fn empezar(&mut self, i: usize) {
        let h = &self.libro.hojas[i];
        if !h.cargada {
            return;
        }
        let (f, c) = h.origen;
        let (mut y, mut x) = (h.alto.pos(f) - h.alto.pos(h.fijas.0), h.ancho.pos(c) - h.ancho.pos(h.fijas.1));
        // It never opens on an empty area.
        if f > h.usadas.0 || c > h.usadas.1 {
            (x, y) = (0., 0.);
        }
        let s = &mut self.est[i];
        s.x = x.max(0.);
        s.y = y.max(0.);
        s.zoom = h.zoom.clamp(0.25, 4.);
        let cur = (if y > 0. && x >= 0. { f } else { 0 }, if x > 0. { c } else { 0 });
        s.ancla = cur;
        s.cur = cur;
    }
    /// Switches to a more complete version of the same workbook.
    pub fn actualizar(&mut self, l: Libro) {
        let antes: Vec<bool> = self.libro.hojas.iter().map(|h| h.cargada).collect();
        if l.hojas.len() != self.est.len() {
            *self = Self::nueva(l);
            return;
        }
        self.grafo = None;
        self.libro = l;
        self.editado = false;
        self.elegido = None;
        self.marcas.clear();
        self.efectos.clear();
        for (i, a) in antes.into_iter().enumerate() {
            if !a {
                self.empezar(i);
            }
        }
        self.graficos.clear();
    }
    /// Sheet names, for `tras_editar`.
    pub fn nombres(&self) -> Vec<String> {
        self.libro.hojas.iter().map(|h| h.nombre.clone()).collect()
    }
    /// Updates whatever depends on the workbook's content.
    pub fn tras_editar(&mut self, antes: &[String]) {
        self.editado = true;
        self.elegido = None;
        self.efectos.clear();
        self.graficos.clear();
        let ahora = self.nombres();
        if ahora.len() != antes.len() {
            let nuevo = |h: &Arc<Hoja>| Estado { x: 0., y: 0., ancla: (0, 0), cur: (0, 0), zoom: h.zoom.clamp(0.25, 4.), sx: 0., sy: 0. };
            self.est = self.libro.hojas.iter().map(|h| antes.iter().position(|n| *n == h.nombre).and_then(|i| self.est.get(i).cloned()).unwrap_or_else(|| nuevo(h))).collect();
            let i = antes.get(self.idx).and_then(|n| ahora.iter().position(|x| x == n)).unwrap_or(self.idx);
            self.idx = i.min(ahora.len().saturating_sub(1));
        }
        if self.hoja().is_some_and(|h| h.oculta) {
            self.idx = self.libro.hojas.iter().position(|h| !h.oculta).unwrap_or(0);
        }
        self.limitar();
    }
    /// On-screen place of a range. It may be outside the view.
    pub fn caja(&self, r: Rango) -> Caja {
        let Some(h) = self.hoja() else { return [0.; 4] };
        let (g, s) = (self.geo(&h), &self.est[self.idx]);
        let z = g.z as f64;
        let eje = |e: &Eje, a: u32, b: u32, ini: f32, fijas: u32, fijo: f32, d: f64| {
            let p = e.pos(a);
            let x = if a < fijas { ini as f64 + p * z } else { (ini + fijo) as f64 + (p - e.pos(fijas) - d) * z };
            (x as f32, ((e.pos(b + 1) - p) * z) as f32)
        };
        let (x, w) = eje(&h.ancho, r.c0, r.c1, self.area[0] + g.cab.0, g.fijas.1, g.fijo.0, s.x);
        let (y, a) = eje(&h.alto, r.f0, r.f1, self.area[1] + g.cab.1, g.fijas.0, g.fijo.1, s.y);
        [x, y, w, a]
    }
    /// Cell area, without the headers.
    pub fn cuerpo(&self) -> Caja {
        let Some(h) = self.hoja() else { return self.area };
        let c = self.geo(&h).cab;
        [self.area[0] + c.0, self.area[1] + c.1, self.area[2] - c.0, self.area[3] - c.1]
    }
    /// Column (or row) whose end edge is under the mouse, in the headers.
    pub fn borde_en(&self, x: f32, y: f32) -> Option<(bool, u32)> {
        let c = self.cuerpo();
        if !dentro(self.area, x, y) {
            return None;
        }
        let (filas, p) = if y < c[1] && x > c[0] {
            (false, x)
        } else if x < c[0] && y > c[1] {
            (true, y)
        } else {
            return None;
        };
        for d in [-4., 4.] {
            let q = if filas { self.donde(x, y + d) } else { self.donde(x + d, y) };
            let Some(i) = q.and_then(|q| if filas { q.0 } else { q.1 }) else { continue };
            let b = self.caja(if filas { Rango { f0: i, c0: 0, f1: i, c1: 0 } } else { Rango { f0: 0, c0: i, f1: 0, c1: i } });
            let fin = if filas { b[1] + b[3] } else { b[0] + b[2] };
            if (fin - p).abs() <= 4. {
                return Some((filas, i));
            }
        }
        None
    }
    pub fn en_tirador(&self, x: f32, y: f32) -> bool {
        let Some((r, _)) = self.seleccion() else { return false };
        if r.f1 - r.f0 == MAX_FILAS - 1 || r.c1 - r.c0 == MAX_COLS - 1 {
            return false;
        }
        let (b, c) = (self.caja(r), self.cuerpo());
        dentro(c, x, y) && (x - b[0] - b[2]).abs() <= 5. && (y - b[1] - b[3]).abs() <= 5.
    }
    /// Object under the mouse, and whether it is by its resize handle.
    pub fn objeto_en(&self, x: f32, y: f32) -> Option<(usize, bool)> {
        if !dentro(self.cuerpo(), x, y) {
            return None;
        }
        let tira = |c: &Caja| (x - c[0] - c[2]).abs() <= TIRADOR / 2. + 2. && (y - c[1] - c[3]).abs() <= TIRADOR / 2. + 2.;
        if let Some((_, i)) = self.cajas.iter().find(|c| self.elegido == Some(c.1) && tira(&c.0)) {
            return Some((*i, true));
        }
        self.cajas.iter().rev().find(|c| dentro(c.0, x, y)).map(|c| (c.1, false))
    }
    /// While dragging: where it would land, on screen and in sheet pixels.
    pub fn arrastrar_objeto(&self, i: usize, tam: bool, d: (f32, f32)) -> Option<(Caja, [f64; 4])> {
        let h = self.hoja()?;
        let c = self.cajas.iter().find(|c| c.1 == i)?.0;
        let z = self.geo(&h).z;
        let mut r = hoja::objetos::caja(&h, &h.objetos.get(i)?.ancla);
        let k = if tam { 2 } else { 0 };
        let min = if tam { 24. } else { 0. };
        let (x, y) = ((r[k] + (d.0 / z) as f64).max(min), (r[k + 1] + (d.1 / z) as f64).max(min));
        let (dx, dy) = (((x - r[k]) as f32) * z, ((y - r[k + 1]) as f32) * z);
        (r[k], r[k + 1]) = (x, y);
        Some((if tam { [c[0], c[1], c[2] + dx, c[3] + dy] } else { [c[0] + dx, c[1] + dy, c[2], c[3]] }, r))
    }
    /// Scrolls just enough for the object to be visible.
    pub fn ver_objeto(&mut self, i: usize) {
        let Some(h) = self.hoja() else { return };
        let Some(o) = h.objetos.get(i) else { return };
        let c = hoja::objetos::caja(&h, &o.ancla);
        let fijas = self.geo(&h).fijas;
        for (vertical, a, largo, ini) in [(false, c[0], c[2], h.ancho.pos(fijas.1)), (true, c[1], c[3], h.alto.pos(fijas.0))] {
            let (pos, vis, _) = self.barra(vertical);
            let a = a - ini;
            if a < pos || a + largo > pos + vis {
                self.ir(vertical, (a + largo + 24. - vis).min(a - 12.).max(0.));
            }
        }
    }
    /// Width that just fits the contents of a column, in sheet pixels.
    pub fn ancho_justo(&self, c: u32, f: &mut Fuentes) -> f32 {
        let Some(h) = self.hoja() else { return 64. };
        let (mut w, l) = (0f32, &self.libro);
        for (fi, x) in h.en_rango(Rango { f0: 0, c0: c, f1: MAX_FILAS - 1, c1: c }).filter(|x| x.1.tipo != Tipo::Vacia).take(20_000) {
            if h.combinada(fi, c).is_some_and(|m| m.c1 > m.c0) {
                continue;
            }
            let e = l.estilos.estilo(x.estilo);
            let fu = l.estilos.fuente(e);
            let cara = f.buscar(&fu.nombre, fu.negrita, fu.cursiva);
            let t = l.texto(&h, x).formateado.texto;
            let a = t.lines().take(50).map(|s| f.ancho(&cara, s)).fold(0f32, f32::max);
            w = w.max(a * fu.tam * 96. / 72. + 7. + e.sangria as f32 * 9.);
        }
        if w == 0. { 64. } else { w.ceil().clamp(16., 1000.) }
    }
    pub fn elegir(&mut self, r: Rango) {
        if let Some(s) = self.est.get_mut(self.idx) {
            s.ancla = (r.f0, r.c0);
            s.cur = (r.f1, r.c1);
        }
    }
    pub fn hoja(&self) -> Option<Arc<Hoja>> {
        self.libro.hojas.get(self.idx).cloned()
    }
    pub fn ir_a_hoja(&mut self, i: usize) {
        if i < self.libro.hojas.len() {
            self.idx = i;
            self.elegido = None;
            self.efectos.clear();
            self.graficos.clear();
        }
    }
    pub fn hoja_vecina(&mut self, d: i32) {
        let n = self.libro.hojas.len() as i32;
        let mut i = self.idx as i32 + d;
        while i >= 0 && i < n {
            if !self.libro.hojas[i as usize].oculta {
                return self.ir_a_hoja(i as usize);
            }
            i += d;
        }
    }
    pub fn zoom(&self) -> f32 {
        self.est.get(self.idx).map_or(1., |e| e.zoom)
    }
    pub fn poner_zoom(&mut self, z: f32) {
        if let Some(e) = self.est.get_mut(self.idx) {
            e.zoom = z.clamp(0.25, 4.);
        }
        self.limitar();
    }

    fn geo(&self, h: &Hoja) -> Geo {
        let z = self.zoom();
        let cifras = (h.alto.indice(self.est[self.idx].y + self.area[3] as f64 / z as f64 + h.alto.pos(h.fijas.0), MAX_FILAS) + 1).to_string().len().max(3);
        let margen = esquema::margen(h, z);
        let cab = ((cifras as f32 * 7.5 + 12.) * z.max(0.7) + margen.0, 20. * z.max(0.7) + margen.1);
        let mut fijas = h.fijas;
        let mut fijo = ((h.ancho.pos(fijas.1) * z as f64) as f32, (h.alto.pos(fijas.0) * z as f64) as f32);
        // Frozen panes that fill the window would make the rest impossible to see.
        if fijo.0 > (self.area[2] - cab.0) * 0.8 {
            (fijas.1, fijo.0) = (0, 0.);
        }
        if fijo.1 > (self.area[3] - cab.1) * 0.8 {
            (fijas.0, fijo.1) = (0, 0.);
        }
        let mut g = Geo { cab, fijas, fijo, z, margen, ini: (0., 0.), tope: fijas };
        self.split_geo(h, &mut g);
        g
    }

    /// Position, visible part and total, in sheet pixels.
    pub fn barra(&self, vertical: bool) -> (f64, f64, f64) {
        let Some(h) = self.hoja() else { return (0., 1., 1.) };
        let g = self.geo(&h);
        let s = &self.est[self.idx];
        let (eje, pos, fija, usado, tope, largo) = if vertical {
            (&h.alto, s.y, g.fijas.0, h.usadas.0, MAX_FILAS, self.area[3] - g.cab.1 - g.fijo.1)
        } else {
            (&h.ancho, s.x, g.fijas.1, h.usadas.1, MAX_COLS, self.area[2] - g.cab.0 - g.fijo.0)
        };
        let vis = (largo / g.z).max(1.) as f64;
        let ini = eje.pos(fija);
        let mut fin = eje.pos(usado.min(tope));
        for o in &h.objetos {
            let (_, b) = extremos(o.ancla, &h, vertical);
            fin = fin.max(b);
        }
        let hoja_entera = (eje.pos(tope) - ini).max(vis);
        let total = (fin - ini + vis * 0.6).max(pos + vis).min(hoja_entera);
        (pos, vis, total.max(vis))
    }
    pub fn ir(&mut self, vertical: bool, p: f64) {
        let (_, vis, total) = self.barra(vertical);
        let p = p.clamp(0., (total - vis).max(0.));
        if let Some(s) = self.est.get_mut(self.idx) {
            if vertical {
                s.y = p
            } else {
                s.x = p
            }
        }
    }
    pub fn desplazar(&mut self, dx: f64, dy: f64) {
        let z = self.zoom() as f64;
        let (x, y) = self.est.get(self.idx).map_or((0., 0.), |s| (s.x, s.y));
        self.ir(false, x + dx / z);
        self.ir(true, y + dy / z);
    }
    fn limitar(&mut self) {
        self.desplazar(0., 0.);
    }

    pub fn pintar(&mut self, l: &mut Lienzo, p: &mut Pintor, f: &mut Fuentes, area: Caja, e: f32, t: &Tema) {
        if std::mem::take(&mut self.preparar_grafo) {
            self.grafo = hoja::recalculo::preparar(&self.libro);
        }
        self.area = area;
        self.e = e;
        self.incompleto = false;
        self.orto.empezar();
        self.botones.clear();
        self.cajas.clear();
        if self.efectos.len() > 100_000 {
            self.efectos.clear();
        }
        let Some(h) = self.hoja() else { return };
        let g = self.geo(&h);
        let z = g.z as f64;
        let s = self.est[self.idx].clone();
        let mut o: Vec<Orden> = vec![];
        let [ax, ay, aw, ah] = area;
        o.push(Orden::Recorte { x: ax, y: ay, w: aw, h: ah });
        o.push(Orden::Rect { x: ax, y: ay, w: aw, h: ah, color: 0xFFFFFF });
        let (ox, oy) = (ax + g.cab.0, ay + g.cab.1);
        let (pf, pc) = (h.alto.pos(g.fijas.0), h.ancho.pos(g.fijas.1));
        let resto = (aw - g.cab.0 - g.fijo.0, ah - g.cab.1 - g.fijo.1);
        let ff = visibles(&h.alto, g.ini.1, g.fijo.1 as f64 / z, g.tope.0);
        let fc = visibles(&h.ancho, g.ini.0, g.fijo.0 as f64 / z, g.tope.1);
        let mf = visibles(&h.alto, pf + s.y, resto.1 as f64 / z, MAX_FILAS);
        let mc = visibles(&h.ancho, pc + s.x, resto.0 as f64 / z, MAX_COLS);
        // On-screen origin of the sheet's position 0, for each area.
        let red = |v: f64| ((v * e as f64).round() / e as f64) as f32;
        let y_de = |fija: bool, p: f64| red(oy as f64 + if fija { (p - g.ini.1) * z } else { g.fijo.1 as f64 + (p - pf - s.y) * z });
        let x_de = |fija: bool, p: f64| red(ox as f64 + if fija { (p - g.ini.0) * z } else { g.fijo.0 as f64 + (p - pc - s.x) * z });
        for (vf, vc, kf, kc) in [(&mf, &mc, false, false), (&ff, &mc, true, false), (&mf, &fc, false, true), (&ff, &fc, true, true)] {
            if vf.is_empty() || vc.is_empty() {
                continue;
            }
            let zona = [
                ox + if kc { 0. } else { g.fijo.0 },
                oy + if kf { 0. } else { g.fijo.1 },
                if kc { g.fijo.0 } else { resto.0 },
                if kf { g.fijo.1 } else { resto.1 },
            ];
            o.push(Orden::Recorte { x: zona[0], y: zona[1], w: zona[2], h: zona[3] });
            self.zona(&h, vf, vc, &|p| x_de(kc, p), &|p| y_de(kf, p), g.z, f, &mut o, t);
            o.push(Orden::FinRecorte);
        }
        // Separator of the frozen area, or the bars of a split window.
        self.paint_split_bars(&g, &mut o);
        if g.fijo.0 > 0. {
            let x = ox + g.fijo.0;
            o.push(Orden::Rect { x: x - 1. / e, y: ay, w: 1. / e, h: ah, color: 0x9AA0A6 });
        }
        if g.fijo.1 > 0. {
            let y = oy + g.fijo.1;
            o.push(Orden::Rect { x: ax, y: y - 1. / e, w: aw, h: 1. / e, color: 0x9AA0A6 });
        }
        self.cabeceras(&g, &s, [&ff, &mf], [&fc, &mc], &x_de, &y_de, f, &mut o, t);
        self.pintar_esquema(&h, &g, [&ff, &mf], [&fc, &mc], &x_de, &y_de, f, &mut o, t);
        o.push(Orden::FinRecorte);
        self.incompleto |= self.orto.falta();
        p.pintar(l, &o, e, 0., 0.);
    }

    #[allow(clippy::too_many_arguments)]
    fn cabeceras(&self, g: &Geo, s: &Estado, vf: [&Tramos; 2], vc: [&Tramos; 2], x_de: &dyn Fn(bool, f64) -> f32, y_de: &dyn Fn(bool, f64) -> f32, f: &mut Fuentes, o: &mut Vec<Orden>, t: &Tema) {
        let [ax, ay, aw, ah] = self.area;
        let (cw, ch) = g.cab;
        let px = 1. / self.e;
        let r = rango(s);
        let cara = f.buscar("Carlito", false, false);
        let tam = 13. * g.z.max(0.7);
        o.push(Orden::Rect { x: ax, y: ay, w: aw, h: ch, color: t.barra });
        o.push(Orden::Rect { x: ax, y: ay, w: cw, h: ah, color: t.barra });
        let mut una = |o: &mut Vec<Orden>, c: Caja, texto: String, marcada: bool, columna: bool| {
            let [x, y, w, h] = c;
            if marcada {
                o.push(Orden::Rect { x, y, w, h, color: t.cabecera_activa });
            }
            let forma = f.formar(&cara, &texto);
            let an = forma.ancho * tam;
            if an <= w + 2. && h > tam * 0.6 {
                let base = y + h / 2. + cara.altura_x * tam * 0.65;
                o.push(Orden::Texto { x: x + (w - an) / 2., y: base, tam, color: t.texto, forma, giro: 0. });
            }
            o.push(if columna {
                Orden::Rect { x: x + w - px, y, w: px, h, color: t.linea }
            } else {
                Orden::Rect { x, y: y + h - px, w, h: px, color: t.linea }
            });
        };
        for k in [0, 1] {
            let fija = k == 0;
            let (x, w) = if fija { (ax + cw, g.fijo.0) } else { (ax + cw + g.fijo.0, aw - cw - g.fijo.0) };
            o.push(Orden::Recorte { x, y: ay, w, h: ch });
            for (c, p, q) in vc[k] {
                let (a, b) = (x_de(fija, *p), x_de(fija, p + q));
                una(o, [a, ay + g.margen.1, b - a, ch - g.margen.1], letras(*c), *c >= r.c0 && *c <= r.c1, true);
            }
            o.push(Orden::FinRecorte);
            let (y, h) = if fija { (ay + ch, g.fijo.1) } else { (ay + ch + g.fijo.1, ah - ch - g.fijo.1) };
            o.push(Orden::Recorte { x: ax, y, w: cw, h });
            for (n, p, q) in vf[k] {
                let (a, b) = (y_de(fija, *p), y_de(fija, p + q));
                una(o, [ax + g.margen.0, a, cw - g.margen.0, b - a], (n + 1).to_string(), *n >= r.f0 && *n <= r.f1, false);
            }
            o.push(Orden::FinRecorte);
        }
        o.push(Orden::Rect { x: ax, y: ay + ch - px, w: aw, h: px, color: t.linea });
        o.push(Orden::Rect { x: ax + cw - px, y: ay, w: px, h: ah, color: t.linea });
    }

    #[allow(clippy::too_many_arguments)]
    fn zona(&mut self, h: &Arc<Hoja>, vf: &Tramos, vc: &Tramos, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, z: f32, f: &mut Fuentes, o: &mut Vec<Orden>, t: &Tema) {
        let px = 1. / self.e;
        let vis = Rango { f0: vf[0].0, c0: vc[0].0, f1: vf[vf.len() - 1].0, c1: vc[vc.len() - 1].0 };
        let caja = |r: &Rango| {
            let (x0, y0) = (xd(h.ancho.pos(r.c0)), yd(h.alto.pos(r.f0)));
            [x0, y0, xd(h.ancho.pos(r.c1 + 1)) - x0, yd(h.alto.pos(r.f1 + 1)) - y0]
        };
        let (x0, y0) = (xd(vc[0].1), yd(vf[0].1));
        let (x1, y1) = (xd(vc[vc.len() - 1].1 + vc[vc.len() - 1].2), yd(vf[vf.len() - 1].1 + vf[vf.len() - 1].2));
        let papel = self.papel;
        let cuadricula = if papel { h.impresion.cuadricula } else { h.cuadricula };
        if cuadricula {
            for (_, p, q) in vf {
                o.push(Orden::Rect { x: x0, y: yd(p + q) - px, w: x1 - x0, h: px, color: 0xE1E1E1 });
            }
            for (_, p, q) in vc {
                o.push(Orden::Rect { x: xd(p + q) - px, y: y0, w: px, h: y1 - y0, color: 0xE1E1E1 });
            }
        }
        let comb: Vec<Rango> =
            h.combinadas.iter().filter(|r| r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0).copied().collect();
        let en_comb = |f, c| comb.iter().find(|r| r.contiene(f, c)).copied();
        let l = self.libro.clone();
        let idx = self.idx;
        // A rule may look at thousands of cells: what is computed is kept, and what there is no time
        // to compute in this frame is left for the next one.
        let (hechos, falta) = (RefCell::new(std::mem::take(&mut self.efectos)), Cell::new(false));
        let inicio = Instant::now();
        let efecto = |f: u32, c: u32| {
            if h.condicional.is_empty() {
                return None;
            }
            if let Some(e) = hechos.borrow().get(&(f, c)) {
                return e.clone();
            }
            if !papel && inicio.elapsed() > Duration::from_millis(25) {
                falta.set(true);
                return None;
            }
            let e = hoja::condicional::efecto(&l, h, f, c);
            hechos.borrow_mut().insert((f, c), e.clone());
            e
        };
        // Backgrounds.
        let pinta_fondo = |fi: u32, c: u32, b: Caja, o: &mut Vec<Orden>, forzar: bool| {
            let ef = efecto(fi, c);
            let color = ef
                .as_ref()
                .and_then(|e| e.dif.relleno)
                .or(l.estilos.estilo(h.estilo(fi, c)).relleno)
                .or_else(|| tabla(h, fi, c).and_then(|t| t.fondo));
            if let Some(color) = color.or(forzar.then_some(0xFFFFFF)) {
                o.push(Orden::Rect { x: b[0] - px, y: b[1] - px, w: b[2] + px, h: b[3] + px, color });
            }
            if let Some((k, color)) = ef.as_ref().and_then(|e| e.barra) {
                let w = (b[2] - 4. * px) * k.clamp(0., 1.);
                o.push(Orden::Rect { x: b[0] + px, y: b[1] + px, w, h: b[3] - 3. * px, color });
            }
            if let Some((k, i)) = ef.and_then(|e| e.icono) {
                adornos::icono(o, k, i, b, px);
            }
            if let Some(m) = h.minigraficos.is_empty().then_some(None).unwrap_or_else(|| h.minigrafico(fi, c)) {
                adornos::minigrafico(o, &l, idx, m, b, px, z);
            }
        };
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            for (c, p, q) in vc {
                if comb.is_empty() || en_comb(*fi, *c).is_none() {
                    let x = xd(*p);
                    pinta_fondo(*fi, *c, [x, y, xd(p + q) - x, y2 - y], o, false);
                }
            }
        }
        for r in &comb {
            let mut b = caja(r);
            if cuadricula {
                b[2] -= px;
                b[3] -= px;
            }
            pinta_fondo(r.f0, r.c0, b, o, true);
        }
        // Texts. Also those of neighbouring cells outside the view that overflow into it.
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            let v = h.fila(*fi);
            let lleno = |x: &&Celda| x.tipo != Tipo::Vacia;
            let a = v.partition_point(|x| (x.col as u32) < vis.c0);
            let b = v.partition_point(|x| x.col as u32 <= vis.c1);
            let izq = v[..a].iter().rev().find(lleno);
            let der = v[b..].iter().find(lleno);
            let mut dentro: Vec<&Celda> = izq.into_iter().chain(v[a..b].iter().filter(lleno)).chain(der).collect();
            dentro.retain(|x| en_comb(*fi, x.col as u32).is_none());
            for x in &dentro {
                let c = x.col as u32;
                let w = h.ancho.tam(c);
                if w <= 0. {
                    continue;
                }
                let p = h.ancho.pos(c);
                let (bx, bx2) = (xd(p), xd(p + w));
                let i = v.partition_point(|y| (y.col as u32) < c);
                let sig = v[i + 1..].iter().find(lleno).map_or(f32::INFINITY, |n| xd(h.ancho.pos(n.col as u32)));
                let ant = v[..i].iter().rev().find(lleno).map_or(f32::NEG_INFINITY, |n| xd(h.ancho.pos(n.col as u32 + 1)));
                self.celda(h, *fi, x, [bx, y, bx2 - bx, y2 - y], (ant, sig), z, efecto(*fi, c), f, o);
            }
        }
        for r in &comb {
            if let Some(x) = h.celda(r.f0, r.c0).filter(|x| x.tipo != Tipo::Vacia) {
                let b = caja(r);
                self.celda(h, r.f0, x, b, (b[0], b[0] + b[2]), z, efecto(r.f0, r.c0), f, o);
            }
        }
        // Borders.
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            for (c, p, q) in vc {
                let e = l.estilos.estilo(h.estilo(*fi, *c));
                let ef = efecto(*fi, *c).and_then(|e| e.dif.borde);
                let b = ef.as_ref().unwrap_or_else(|| l.estilos.borde(e));
                let tb = tabla(h, *fi, *c).filter(|t| t.lineas.is_some());
                if tb.is_none() && b.izq.is_none() && b.der.is_none() && b.arr.is_none() && b.aba.is_none() && b.diag.is_none() {
                    continue;
                }
                let (x, x2) = (xd(*p), xd(p + q));
                let m = if comb.is_empty() { None } else { en_comb(*fi, *c) };
                let borde = |k: bool| m.is_none() || k;
                let (x, x2, y, y2) = (x - px / 2., x2 - px / 2., y - px / 2., y2 - px / 2.);
                if let Some(c) = tb.and_then(|t| t.lineas) {
                    trazo(o, &Some((Trazo::Fino, c)), (x, y), (x2, y), px);
                    trazo(o, &Some((Trazo::Fino, c)), (x, y2), (x2, y2), px);
                }
                if borde(m.is_some_and(|m| m.c0 == *c)) {
                    trazo(o, &b.izq, (x, y), (x, y2), px);
                }
                if borde(m.is_some_and(|m| m.c1 == *c)) {
                    trazo(o, &b.der, (x2, y), (x2, y2), px);
                }
                if borde(m.is_some_and(|m| m.f0 == *fi)) {
                    trazo(o, &b.arr, (x, y), (x2, y), px);
                }
                if borde(m.is_some_and(|m| m.f1 == *fi)) {
                    trazo(o, &b.aba, (x, y2), (x2, y2), px);
                }
                if m.is_none() && b.diag_baja {
                    trazo(o, &b.diag, (x, y), (x2, y2), px);
                }
                if m.is_none() && b.diag_sube {
                    trazo(o, &b.diag, (x, y2), (x2, y), px);
                }
            }
        }
        self.efectos = hechos.into_inner();
        self.incompleto |= falta.get();
        // Search results.
        let a = self.hallazgos.partition_point(|x| x.0 < vis.f0);
        let b = self.hallazgos.partition_point(|x| x.0 <= vis.f1);
        for (i, (fi, c)) in self.hallazgos[a..b].iter().enumerate().filter(|(_, x)| x.1 >= vis.c0 && x.1 <= vis.c1) {
            let b = caja(&en_comb(*fi, *c).unwrap_or(Rango { f0: *fi, c0: *c, f1: *fi, c1: *c }));
            let color = if a + i == self.cual { 0xFF8C00 } else { 0xFFE000 };
            o.push(Orden::Velo { x: b[0], y: b[1], w: b[2], h: b[3], color, alfa: 0.3 });
            o.extend(marco(b[0], b[1], b[2] - px, b[3] - px, 1.5, color));
        }
        // Objects.
        for (i, ob) in h.objetos.iter().enumerate() {
            let ((a, b), (c, d)) = (extremos(ob.ancla, h, false), extremos(ob.ancla, h, true));
            let (x, y) = (xd(a), yd(c));
            let (w, hh) = (xd(b) - x, yd(d) - y);
            if x > x1 || y > y1 || x + w < x0 || y + hh < y0 || w < 1. || hh < 1. {
                continue;
            }
            self.objeto(i, &ob.contenido, [x, y, w, hh], z, f, o);
            if !papel {
                self.cajas.push(([x, y, w, hh], i));
                if self.elegido == Some(i) {
                    o.extend(marco(x - 1., y - 1., w + 2., hh + 2., 2., t.acento));
                    o.push(Orden::Rect { x: x + w - TIRADOR / 2. - 1., y: y + hh - TIRADOR / 2. - 1., w: TIRADOR + 2., h: TIRADOR + 2., color: 0xFFFFFF });
                    o.push(Orden::Rect { x: x + w - TIRADOR / 2., y: y + hh - TIRADOR / 2., w: TIRADOR, h: TIRADOR, color: t.acento });
                }
            }
        }
        if papel {
            return;
        }
        if let Some([x, y, w, hh]) = self.fantasma {
            o.push(Orden::Velo { x, y, w, h: hh, color: t.acento, alfa: 0.12 });
            o.extend(marco(x, y, w, hh, 1.5, t.acento));
        }
        for (p, _) in h.comentarios.range((vis.f0, 0)..=(vis.f1, u32::MAX)).filter(|x| x.0.1 >= vis.c0 && x.0.1 <= vis.c1) {
            let b = caja(&en_comb(p.0, p.1).unwrap_or(Rango::una(p.0, p.1)));
            let (x, y, k) = (b[0] + b[2] - px, b[1], (7. * z).min(b[2]).min(b[3]));
            o.push(Orden::Poligono { puntos: vec![(x - k, y), (x, y), (x, y + k)], color: 0xE02B20 });
        }
        if let Some(g) = h.filtro.as_ref().filter(|g| g.rango.f0 >= vis.f0 && g.rango.f0 <= vis.f1) {
            for c in g.rango.c0.max(vis.c0)..=g.rango.c1.min(vis.c1) {
                let b = caja(&en_comb(g.rango.f0, c).unwrap_or(Rango::una(g.rango.f0, c)));
                let k = (16. * z.max(0.8)).min(b[3] - 2.).min(b[2] - 2.);
                if k < 7. || h.ancho.tam(c) == 0. {
                    continue;
                }
                let q = [b[0] + b[2] - k - 2., b[1] + b[3] - k - 2., k, k];
                let activo = g.criterios.contains_key(&c);
                o.push(Orden::Rect { x: q[0], y: q[1], w: k, h: k, color: if activo { t.acento } else { 0xF3F4F6 } });
                o.extend(marco(q[0], q[1], k, k, px, if activo { t.acento } else { 0x9AA0A6 }));
                let (x, y, u) = (q[0] + k / 2., q[1] + k / 2., k * 0.24);
                // Arrow, or funnel if the column is filtered.
                let puntos = if activo { vec![(x - u, y - u), (x + u, y - u), (x + u * 0.3, y + u * 0.1), (x + u * 0.3, y + u * 1.2), (x - u * 0.3, y + u * 0.9), (x - u * 0.3, y + u * 0.1)] } else { vec![(x - u, y - u * 0.5), (x + u, y - u * 0.5), (x, y + u * 0.7)] };
                o.push(Orden::Poligono { puntos, color: if activo { 0xFFFFFF } else { 0x4B5058 } });
                let [cx, cy, cw, ch] = self.cuerpo();
                if q[0] >= cx && q[1] >= cy && q[0] + k <= cx + cw && q[1] + k <= cy + ch {
                    self.botones.push((q, c));
                }
            }
        }
        // Selection.
        let s = &self.est[self.idx];
        let r = self.ampliar(h, rango(s));
        if r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0 {
            let b = caja(&r);
            if r.f0 != r.f1 || r.c0 != r.c1 {
                o.push(Orden::Velo { x: b[0], y: b[1], w: b[2], h: b[3], color: t.acento, alfa: 0.14 });
            }
            o.extend(marco(b[0] - px, b[1] - px, b[2] + px, b[3] + px, 2., t.acento));
            o.push(Orden::Rect { x: b[0] + b[2] - 4., y: b[1] + b[3] - 4., w: 7., h: 7., color: 0xFFFFFF });
            o.push(Orden::Rect { x: b[0] + b[2] - 3., y: b[1] + b[3] - 3., w: 6., h: 6., color: t.acento });
        }
        for (r, color) in self.marcas.iter().copied().chain(self.relleno.map(|r| (r, t.acento))) {
            if r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0 {
                let b = caja(&r);
                let (x, y, x2, y2) = (b[0], b[1], b[0] + b[2] - px, b[1] + b[3] - px);
                for (a, b) in [((x, y), (x2, y)), ((x, y2), (x2, y2)), ((x, y), (x, y2)), ((x2, y), (x2, y2))] {
                    o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: 2., color, patron: Patron::Rayas });
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn celda(&self, h: &Hoja, fi: u32, c: &Celda, b: Caja, lim: (f32, f32), z: f32, ef: Option<hoja::condicional::Efecto>, f: &mut Fuentes, o: &mut Vec<Orden>) {
        let l = &self.libro;
        let est = l.estilos.estilo(c.estilo);
        let fu = l.estilos.fuente(est);
        let tc = l.texto(h, c);
        let mut texto = tc.formateado.texto;
        if texto.is_empty() {
            return;
        }
        if ef.as_ref().is_some_and(|e| e.sin_valor) {
            return;
        }
        let dif = ef.map(|e| e.dif);
        let tab = tabla(h, fi, c.col as u32);
        let color = tc.formateado.color.or(dif.as_ref().and_then(|d| d.color)).or(fu.color.filter(|c| *c != 0 || tab.is_none())).or(tab.as_ref().and_then(|t| t.letra)).unwrap_or(0);
        let pt = |p: f32| p * 96. / 72. * z;
        let negrita = dif.as_ref().and_then(|d| d.negrita).unwrap_or(fu.negrita || tab.is_some_and(|t| t.negrita));
        let cursiva = dif.as_ref().and_then(|d| d.cursiva).unwrap_or(fu.cursiva);
        let cara = f.buscar(&fu.nombre, negrita, cursiva);
        let mut base = Tramo {
            texto: String::new(),
            cara,
            tam: pt(fu.tam),
            color,
            subrayado: fu.subrayado || dif.as_ref().is_some_and(|d| d.subrayado),
            tachado: fu.tachado || dif.as_ref().is_some_and(|d| d.tachado),
            sube: 0.,
        };
        if fu.posicion != 0 {
            base.tam *= 0.65;
            base.sube = if fu.posicion > 0 { 0.5 } else { -0.2 };
        }
        let pad = 2.5 * z;
        let sangria = est.sangria as f32 * 9. * z;
        let ancho = (b[2] - 2. * pad - sangria).max(1.);
        let alin = match est.h {
            AlinH::General if est.giro != 0 && tc.numero.is_none() => AlinH::Izquierda,
            AlinH::General => tc.alin,
            a => a,
        };
        if tc.numero.is_some() && est.giro == 0 {
            let fmt = l.estilos.formato(c.estilo);
            if f.ancho(&base.cara, &texto) * base.tam > ancho + pad && !est.reducir {
                // A number does not overflow: it is rounded or shown as hash marks.
                let v = tc.numero.unwrap_or(0.);
                let corto = fmt.es_general().then(|| (1..15).rev().map(|n| ooxml::formato::general(v, n)).find(|s| f.ancho(&base.cara, s) * base.tam <= ancho + pad)).flatten();
                texto = corto.unwrap_or_else(|| {
                    let u = f.ancho(&base.cara, "#") * base.tam;
                    "#".repeat(((ancho + pad) / u.max(0.1)).floor().clamp(1., 400.) as usize)
                });
            } else if let Some((i, ch)) = tc.formateado.relleno.filter(|r| texto.is_char_boundary(r.0)) {
                // Accounting format: symbol on one side and figure on the other.
                let (a, d) = texto.split_at(i);
                let (fa, fd) = (f.formar(&base.cara, a), f.formar(&base.cara, d));
                let y = self.base_linea(est.v, b, &base);
                let x = b[0] + pad;
                let xd = b[0] + b[2] - pad - fd.ancho * base.tam;
                let hueco = xd - x - fa.ancho * base.tam;
                let w = f.ancho(&base.cara, &ch.to_string()) * base.tam;
                if ch != ' ' && w > 0. && hueco > w {
                    let r = f.formar(&base.cara, &ch.to_string().repeat((hueco / w).min(400.) as usize));
                    o.push(Orden::Texto { x: x + fa.ancho * base.tam, y, tam: base.tam, color, forma: r, giro: 0. });
                }
                o.push(Orden::Texto { x, y, tam: base.tam, color, forma: fa, giro: 0. });
                o.push(Orden::Texto { x: xd, y, tam: base.tam, color, forma: fd, giro: 0. });
                return;
            }
        }
        let mut tramos = vec![];
        match l.ricos(c).filter(|_| texto == l.crudo(h, c)) {
            Some(r) => {
                let ini = r.first().map_or(0, |x| x.ini);
                if let Some(s) = texto.get(..ini).filter(|s| !s.is_empty()) {
                    tramos.push(Tramo { texto: s.into(), ..base.clone() });
                }
                for (i, x) in r.iter().enumerate() {
                    let fin = r.get(i + 1).map_or(texto.len(), |y| y.ini);
                    let Some(s) = texto.get(x.ini..fin).filter(|s| !s.is_empty()) else { continue };
                    let q = &x.fuente;
                    if q.tam <= 0. {
                        tramos.push(Tramo { texto: s.into(), ..base.clone() });
                        continue;
                    }
                    let mut tam = pt(q.tam);
                    let mut sube = 0.;
                    if q.posicion != 0 {
                        tam *= 0.65;
                        sube = if q.posicion > 0 { 0.5 } else { -0.2 };
                    }
                    tramos.push(Tramo {
                        texto: s.into(),
                        cara: f.buscar(&q.nombre, q.negrita, q.cursiva),
                        tam,
                        color: q.color.unwrap_or(color),
                        subrayado: q.subrayado,
                        tachado: q.tachado,
                        sube,
                    });
                }
            }
            None => tramos.push(Tramo { texto, ..base.clone() }),
        }
        if est.giro == 255 {
            let s: String = tramos.iter().flat_map(|t| t.texto.chars()).filter(|c| *c != '\n').take(500).collect();
            let paso = base.cara.alto() * base.tam;
            let total = paso * s.chars().count() as f32;
            let mut y = match est.v {
                AlinV::Arriba => b[1] + pad,
                AlinV::Centro => b[1] + (b[3] - total) / 2.,
                AlinV::Abajo => b[1] + b[3] - total - pad,
            }
            .max(b[1]);
            o.push(Orden::Recorte { x: b[0], y: b[1], w: b[2], h: b[3] });
            for ch in s.chars() {
                let forma = f.formar(&base.cara, &ch.to_string());
                o.push(Orden::Texto { x: b[0] + (b[2] - forma.ancho * base.tam) / 2., y: y + base.cara.ascenso * base.tam, tam: base.tam, color, forma, giro: 0. });
                y += paso;
            }
            o.push(Orden::FinRecorte);
            return;
        }
        if est.giro != 0 {
            self.girado(est.giro as f32, alin, est.v, &tramos, &base, b, pad, f, o);
            return;
        }
        let ajusta = tc.numero.is_none() && (est.ajustar || alin == AlinH::Justificar);
        let mut ls = componer(&tramos, ajusta.then_some(ancho), b[3], f);
        let mas = |ls: &[crate::texto::Linea]| ls.iter().map(|l| l.ancho).fold(0f32, f32::max);
        if est.reducir && !ajusta && mas(&ls) > ancho {
            let k = (ancho / mas(&ls)).max(0.1);
            tramos.iter_mut().for_each(|t| t.tam *= k);
            ls = componer(&tramos, None, b[3], f);
        }
        let (mut bx, mut bw) = (b[0], b[2]);
        if alin == AlinH::CentroSeleccion {
            // Centred across the following empty cells with the same alignment.
            let mut k = c.col as u32 + 1;
            while k < MAX_COLS && h.celda(fi, k).is_some_and(|x| x.tipo == Tipo::Vacia && l.estilos.estilo(x.estilo).h == AlinH::CentroSeleccion) {
                bw += (h.ancho.tam(k) as f32) * z;
                k += 1;
            }
            bx = b[0];
        }
        let total: f32 = ls.iter().map(|l| l.alto()).sum();
        let w = mas(&ls);
        let mut y = match est.v {
            AlinV::Arriba => b[1] + 0.5 * z,
            AlinV::Centro => b[1] + (b[3] - total) / 2.,
            AlinV::Abajo => b[1] + b[3] - total - 0.5 * z,
        };
        if ajusta || ls.len() > 1 {
            y = y.max(b[1]);
        }
        let sale = w > bw - pad || total > b[3];
        if sale {
            let (a, d) = if ajusta || tc.numero.is_some() { (b[0], b[0] + b[2]) } else { (lim.0.max(-1e5).min(b[0]), lim.1.min(1e5).max(b[0] + b[2])) };
            let (a, d) = match alin {
                AlinH::Derecha => (a, b[0] + b[2]),
                AlinH::Centro | AlinH::CentroSeleccion => (a, d),
                _ => (b[0], d),
            };
            o.push(Orden::Recorte { x: a, y: b[1], w: d - a, h: b[3] });
        }
        let marcas = (!self.papel && !c.formula && matches!(c.tipo, Tipo::Compartido | Tipo::Propio)).then(|| self.orto.marcas(l.crudo(h, c))).flatten();
        let mut sitios = vec![];
        for n in &ls {
            let x = match alin {
                AlinH::Derecha => bx + bw - pad - sangria - n.ancho,
                AlinH::Centro | AlinH::CentroSeleccion => bx + (bw - n.ancho) / 2.,
                _ => bx + pad + sangria,
            };
            n.pintar(&tramos, x, y + n.asc, o);
            if marcas.is_some() {
                sitios.push((x, y + n.asc));
            }
            y += n.alto();
        }
        if let Some(m) = marcas.filter(|_| tramos.iter().map(|t| t.texto.as_str()).collect::<String>() == l.crudo(h, c)) {
            ortografia::subrayar(&self.orto, &m, &ls, &tramos, &sitios, (fi, c.col as u32), 1. / self.e, o);
        }
        if sale {
            o.push(Orden::FinRecorte);
        }
    }

    fn base_linea(&self, v: AlinV, b: Caja, t: &Tramo) -> f32 {
        let (a, d) = ((t.cara.ascenso + t.cara.entrelinea) * t.tam, t.cara.descenso * t.tam);
        match v {
            AlinV::Arriba => b[1] + a,
            AlinV::Centro => b[1] + (b[3] - a - d) / 2. + a,
            AlinV::Abajo => b[1] + b[3] - d - 0.5,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn girado(&self, giro: f32, alin: AlinH, v: AlinV, tramos: &[Tramo], base: &Tramo, b: Caja, pad: f32, f: &mut Fuentes, o: &mut Vec<Orden>) {
        let s: String = tramos.iter().map(|t| t.texto.as_str()).collect::<String>().replace(['\n', '\r'], " ");
        let forma = f.formar(&base.cara, &s);
        let (w, asc, desc) = (forma.ancho * base.tam, base.cara.ascenso * base.tam, base.cara.descenso * base.tam);
        let h = asc + desc;
        let (sn, cs) = giro.to_radians().sin_cos();
        let (bw, bh) = (w * cs.abs() + h * sn.abs(), w * sn.abs() + h * cs.abs());
        let cx = match alin {
            AlinH::Derecha => b[0] + b[2] - pad - bw / 2.,
            AlinH::Centro | AlinH::CentroSeleccion => b[0] + b[2] / 2.,
            _ => b[0] + pad + bw / 2.,
        };
        let cy = match v {
            AlinV::Arriba => b[1] + pad + bh / 2.,
            AlinV::Centro => b[1] + b[3] / 2.,
            AlinV::Abajo => b[1] + b[3] - pad - bh / 2.,
        };
        let (px, py) = (-w / 2., asc - h / 2.);
        let recto = giro.abs() == 90.;
        if recto || bh > b[3] {
            o.push(Orden::Recorte { x: if recto { b[0] } else { b[0] - bw }, y: b[1], w: if recto { b[2] } else { b[2] + 2. * bw }, h: b[3] });
        }
        o.push(Orden::Texto { x: cx + px * cs + py * sn, y: cy - px * sn + py * cs, tam: base.tam, color: base.color, forma, giro });
        if recto || bh > b[3] {
            o.push(Orden::FinRecorte);
        }
    }

    fn objeto(&mut self, i: usize, c: &Contenido, b: Caja, z: f32, f: &mut Fuentes, o: &mut Vec<Orden>) {
        let [x, y, w, h] = b;
        match c {
            Contenido::Imagen(d) => o.push(Orden::Imagen { x, y, w, h, datos: d.clone(), recorte: [0.; 4] }),
            Contenido::Grafico(g) => {
                // Prepared at natural size and scaled with the zoom.
                let k = (self.idx, i);
                if self.graficos.get(&k).is_none_or(|g| (g.0, g.1) != (w, h)) {
                    let v = if self.editado || Libro::sin_copia(g) { dibujo::graficos::dibujar(&self.libro.grafico_al_dia(g, self.idx), 0., 0., w, h, f) } else { dibujo::graficos::dibujar(g, 0., 0., w, h, f) };
                    if self.graficos.len() > 60 {
                        self.graficos.clear();
                    }
                    self.graficos.insert(k, (w, h, v));
                }
                if let Some(g) = self.graficos.get(&k) {
                    let mut v = g.2.clone();
                    v.iter_mut().for_each(|q| maquetacion::mover(q, x, y));
                    o.extend(v);
                }
            }
            Contenido::Forma { texto, relleno, borde, color } => {
                if let Some(c) = relleno {
                    o.push(Orden::Rect { x, y, w, h, color: *c });
                }
                if let Some(c) = borde {
                    o.extend(marco(x, y, w, h, z, *c));
                }
                let cara = f.buscar("Carlito", false, false);
                let t = [Tramo { texto: texto.clone(), cara, tam: 14.6 * z, color: *color, subrayado: false, tachado: false, sube: 0. }];
                let ls = componer(&t, Some((w - 12. * z).max(1.)), h, f);
                o.push(Orden::Recorte { x, y, w, h });
                let mut yy = y + 5. * z;
                for l in ls {
                    l.pintar(&t, x + 6. * z, yy + l.asc, o);
                    yy += l.alto();
                }
                o.push(Orden::FinRecorte);
            }
            Contenido::Otro(n) => dibujo::hueco(o, f, x, y, w, h, n),
        }
    }

    // ---------- Selection ----------

    fn ampliar(&self, h: &Hoja, mut r: Rango) -> Rango {
        if h.combinadas.is_empty() || r.f1 - r.f0 == MAX_FILAS - 1 || r.c1 - r.c0 == MAX_COLS - 1 {
            return r;
        }
        for _ in 0..20 {
            let a = r;
            for m in &h.combinadas {
                if m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0 {
                    r = Rango { f0: r.f0.min(m.f0), c0: r.c0.min(m.c0), f1: r.f1.max(m.f1), c1: r.c1.max(m.c1) };
                }
            }
            if a == r {
                break;
            }
        }
        r
    }
    pub fn seleccion(&self) -> Option<(Rango, (u32, u32))> {
        let h = self.hoja()?;
        let s = self.est.get(self.idx)?;
        Some((self.ampliar(&h, rango(s)), s.ancla))
    }

    /// Cell under the mouse. `None` on an axis means the header.
    pub fn donde(&self, x: f32, y: f32) -> Option<(Option<u32>, Option<u32>)> {
        let h = self.hoja()?;
        let g = self.geo(&h);
        let s = &self.est[self.idx];
        let z = g.z as f64;
        let eje = |p: f32, cab: f32, fijo: f32, fijas: u32, e: &Eje, d: f64, max: u32, ini: f64| {
            if p < cab {
                return None;
            }
            let q = p - cab;
            let v = if q < fijo { ini + q as f64 / z } else { e.pos(fijas) + d + (q - fijo) as f64 / z };
            Some(e.indice(v, max))
        };
        Some((
            eje(y - self.area[1], g.cab.1, g.fijo.1, g.fijas.0, &h.alto, s.y, MAX_FILAS, g.ini.1),
            eje(x - self.area[0], g.cab.0, g.fijo.0, g.fijas.1, &h.ancho, s.x, MAX_COLS, g.ini.0),
        ))
    }
    pub fn pulsar(&mut self, x: f32, y: f32, ampliar: bool) {
        self.elegido = None;
        let Some(d) = self.donde(x, y) else { return };
        let s = &mut self.est[self.idx];
        let (a, b) = match d {
            (None, None) => ((0, 0), (MAX_FILAS - 1, MAX_COLS - 1)),
            (None, Some(c)) => ((0, c), (MAX_FILAS - 1, c)),
            (Some(f), None) => ((f, 0), (f, MAX_COLS - 1)),
            (Some(f), Some(c)) => ((f, c), (f, c)),
        };
        if !ampliar {
            s.ancla = a;
        }
        s.cur = b;
    }
    pub fn arrastrar(&mut self, x: f32, y: f32) {
        let a = self.area;
        // Past the edge, the sheet scrolls.
        let fuera = |p: f32, i: f32, t: f32| if p < i { p - i } else if p > i + t { p - i - t } else { 0. };
        let (dx, dy) = (fuera(x, a[0], a[2]), fuera(y, a[1], a[3]));
        if dx != 0. || dy != 0. {
            self.desplazar(dx as f64 * 0.6, dy as f64 * 0.6);
        }
        let Some(h) = self.hoja() else { return };
        let cab = self.geo(&h).cab;
        let (x, y) = (x.clamp(a[0] + cab.0, a[0] + a[2] - 2.), y.clamp(a[1] + cab.1, a[1] + a[3] - 2.));
        if let Some((Some(f), Some(c))) = self.donde(x, y) {
            let s = &mut self.est[self.idx];
            if s.cur.0 != MAX_FILAS - 1 || s.ancla.0 != 0 {
                s.cur.0 = f;
            }
            if s.cur.1 != MAX_COLS - 1 || s.ancla.1 != 0 {
                s.cur.1 = c;
            }
            if s.cur.0 == MAX_FILAS - 1 && s.ancla.0 == 0 {
                s.cur.1 = c;
            } else if s.cur.1 == MAX_COLS - 1 && s.ancla.1 == 0 {
                s.cur.0 = f;
            }
        }
    }
    pub fn comentario_en(&self, x: f32, y: f32) -> Option<String> {
        let h = self.hoja().filter(|h| !h.comentarios.is_empty())?;
        let (Some(f), Some(c)) = self.donde(x, y)? else { return None };
        let p = h.combinada(f, c).map_or((f, c), |r| (r.f0, r.c0));
        h.comentarios.get(&p).cloned()
    }
    pub fn enlace_en(&self, x: f32, y: f32) -> Option<String> {
        if !dentro(self.area, x, y) {
            return None;
        }
        let (f, c) = self.donde(x, y)?;
        let h = self.hoja()?;
        let (mut f, mut c) = (f?, c?);
        if let Some(r) = h.combinada(f, c) {
            (f, c) = (r.f0, r.c0);
        }
        h.enlace(f, c).map(str::to_string)
    }
    pub fn ir_a_celda(&mut self, f: u32, c: u32) {
        if let Some(s) = self.est.get_mut(self.idx) {
            s.ancla = (f.min(MAX_FILAS - 1), c.min(MAX_COLS - 1));
            s.cur = s.ancla;
        }
        self.enfocar();
    }
    /// Follows an internal link of the form `#Hoja!A1`.
    pub fn ir_a_referencia(&mut self, r: &str) {
        let r = r.trim_start_matches('#');
        if let Some((n, _)) = r.rsplit_once('!') {
            let n = n.trim_matches('\'').replace("''", "'");
            match self.libro.hojas.iter().position(|h| h.nombre.eq_ignore_ascii_case(&n)) {
                Some(i) => self.ir_a_hoja(i),
                None => return,
            }
        }
        if let Some(r) = Rango::leer(r) {
            self.ir_a_celda(r.f0, r.c0);
        }
    }
    /// Scrolls just enough for the moving end of the selection to be visible.
    pub fn enfocar(&mut self) {
        let Some(h) = self.hoja() else { return };
        let g = self.geo(&h);
        let (f, c) = self.est[self.idx].cur;
        let z = g.z as f64;
        let ver = |e: &Eje, i: u32, fijas: u32, d: f64, vis: f64| {
            if i < fijas {
                return d;
            }
            let a = e.pos(i) - e.pos(fijas);
            let b = a + e.tam(i);
            if a < d {
                a
            } else if b > d + vis {
                (b - vis).min(a)
            } else {
                d
            }
        };
        let s = &mut self.est[self.idx];
        if f < MAX_FILAS - 1 || s.ancla.0 != 0 {
            s.y = ver(&h.alto, f, g.fijas.0, s.y, ((self.area[3] - g.cab.1 - g.fijo.1 - 14.) as f64 / z).max(1.));
        }
        if c < MAX_COLS - 1 || s.ancla.1 != 0 {
            s.x = ver(&h.ancho, c, g.fijas.1, s.x, ((self.area[2] - g.cab.0 - g.fijo.0 - 14.) as f64 / z).max(1.));
        }
    }
    pub fn mover(&mut self, df: i64, dc: i64, ampliar: bool, salto: bool) {
        let Some(h) = self.hoja() else { return };
        let (f, c) = self.est[self.idx].cur;
        let lleno = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| x.tipo != Tipo::Vacia);
        let paso = |i: u32, d: i64, max: u32, e: &Eje| {
            let mut n = i as i64 + d;
            let s = d.signum();
            while n > 0 && n < max as i64 - 1 && e.tam(n as u32) == 0. {
                n += s;
            }
            let n = n.clamp(0, max as i64 - 1) as u32;
            if e.tam(n) == 0. { i } else { n }
        };
        // Like Excel: jumps to the edge of the data block.
        let borde = |i: u32, d: i64, max: u32, hay: &dyn Fn(u32) -> bool, usado: u32| {
            let s = d.signum();
            let mut n = i as i64;
            let dentro = |n: i64| n >= 0 && n < max as i64;
            if dentro(n + s) && hay(n as u32) && hay((n + s) as u32) {
                while dentro(n + s) && hay((n + s) as u32) {
                    n += s;
                }
                return n as u32;
            }
            n += s;
            while dentro(n) && !hay(n as u32) {
                if s > 0 && n > usado as i64 {
                    return max - 1;
                }
                n += s;
            }
            n.clamp(0, max as i64 - 1) as u32
        };
        // When leaving a merged cell, movement starts from its edge.
        let m = h.combinada(f, c).filter(|_| !ampliar);
        let (bf, bc) = m.map_or((f, c), |m| (if df > 0 { m.f1 } else { m.f0 }, if dc > 0 { m.c1 } else { m.c0 }));
        let (mut nf, mut nc) = (f, c);
        if df != 0 {
            nf = if salto { borde(f, df, MAX_FILAS, &|k| lleno(k, c), h.usadas.0) } else { paso(bf, df, MAX_FILAS, &h.alto) };
        }
        if dc != 0 {
            nc = if salto { borde(c, dc, MAX_COLS, &|k| lleno(f, k), h.usadas.1) } else { paso(bc, dc, MAX_COLS, &h.ancho) };
        }
        self.poner_cursor(nf, nc, ampliar);
    }
    pub fn poner_cursor(&mut self, f: u32, c: u32, ampliar: bool) {
        let s = &mut self.est[self.idx];
        s.cur = (f, c);
        if !ampliar {
            s.ancla = s.cur;
        }
        self.enfocar();
    }
    pub fn pagina(&mut self, d: i64, ampliar: bool) {
        let Some(h) = self.hoja() else { return };
        let (_, vis, _) = self.barra(true);
        let (f, c) = self.est[self.idx].cur;
        let p = (h.alto.pos(f) + d as f64 * vis * 0.9).max(0.);
        self.desplazar(0., d as f64 * vis * 0.9 * self.zoom() as f64);
        self.poner_cursor(h.alto.indice(p, MAX_FILAS), c, ampliar);
    }
    pub fn inicio(&mut self, todo: bool, ampliar: bool) {
        let f = if todo { 0 } else { self.est[self.idx].cur.0 };
        self.poner_cursor(f, 0, ampliar);
    }
    pub fn fin(&mut self, ampliar: bool) {
        let Some(h) = self.hoja() else { return };
        self.poner_cursor(h.usadas.0.saturating_sub(1), h.usadas.1.saturating_sub(1), ampliar);
    }
    pub fn todo(&mut self) {
        let s = &mut self.est[self.idx];
        s.ancla = (0, 0);
        s.cur = (MAX_FILAS - 1, MAX_COLS - 1);
    }

    /// Tab-separated text, as Excel copies it.
    pub fn copiar(&self) -> String {
        const MAX: usize = 64 << 20;
        let (Some(h), Some((r, _))) = (self.hoja(), self.seleccion()) else { return String::new() };
        let una = r.f0 == r.f1 && r.c0 == r.c1 || self.hoja().and_then(|h| h.combinada(r.f0, r.c0)) == Some(r);
        if una {
            return self.libro.visible(&h, r.f0, r.c0);
        }
        let (f1, c1) = (r.f1.min(h.usadas.0.saturating_sub(1)), r.c1.min(h.usadas.1.saturating_sub(1)));
        let mut s = String::new();
        for f in r.f0..=f1.max(r.f0) {
            if f > f1 || s.len() > MAX {
                break;
            }
            // Rows hidden by a filter are not copied.
            if h.filtro.is_some() && h.alto.tam(f) == 0. {
                continue;
            }
            let mut c = r.c0;
            for x in h.fila(f).iter().filter(|x| x.col as u32 >= r.c0 && x.col as u32 <= c1) {
                while c < x.col as u32 {
                    s.push('\t');
                    c += 1;
                }
                let t = self.libro.texto(&h, x).formateado.texto.replace('\u{2007}', " ");
                if t.contains(['\t', '\n', '"']) {
                    s.push('"');
                    s += &t.replace('"', "\"\"");
                    s.push('"');
                } else {
                    s += &t;
                }
            }
            while c < c1 {
                s.push('\t');
                c += 1;
            }
            s.push('\n');
        }
        s
    }
    /// Sum, average and count of the selection.
    pub fn resumen(&self) -> Option<String> {
        let (h, (r, _)) = (self.hoja()?, self.seleccion()?);
        if r.f0 == r.f1 && r.c0 == r.c1 || h.combinada(r.f0, r.c0) == Some(r) {
            return None;
        }
        let (mut n, mut k, mut s) = (0u64, 0u64, 0f64);
        for (_, c) in h.en_rango(r) {
            n += (c.tipo != Tipo::Vacia) as u64;
            if let Some(v) = self.libro.numero(c) {
                k += 1;
                s += v;
            }
        }
        let g = |v| ooxml::formato::general(v, 11);
        match (n, k) {
            (0, _) => None,
            (n, 0) => Some(trf!("Recuento: {}", n)),
            _ => Some(trf!("Promedio: {}    Recuento: {}    Suma: {}", g(s / k as f64), n, g(s))),
        }
    }

    /// With the find options (case, whole words, regular expressions).
    pub fn buscar_patron(&mut self, p: &busqueda::Patron) {
        let v = self.hoja().map(|h| self.libro.buscar_patron(&h, p, &Default::default())).unwrap_or_default();
        self.poner_hallazgos(v);
    }
    pub fn poner_hallazgos(&mut self, v: Vec<(u32, u32)>) {
        self.hallazgos = v;
        let cur = self.est.get(self.idx).map_or((0, 0), |s| s.cur);
        self.cual = self.hallazgos.partition_point(|x| *x < cur);
        if self.cual >= self.hallazgos.len() {
            self.cual = 0;
        }
        self.mostrar();
    }
    pub fn siguiente(&mut self, d: i32) {
        let n = self.hallazgos.len() as i32;
        if n > 0 {
            self.cual = (self.cual as i32 + d).rem_euclid(n) as usize;
            self.mostrar();
        }
    }
    fn mostrar(&mut self) {
        if let Some((f, c)) = self.hallazgos.get(self.cual).copied() {
            self.ir_a_celda(f, c);
        }
    }
}

fn rango(s: &Estado) -> Rango {
    Rango { f0: s.ancla.0.min(s.cur.0), c0: s.ancla.1.min(s.cur.1), f1: s.ancla.0.max(s.cur.0), c1: s.ancla.1.max(s.cur.1) }
}

/// Start and end of an object on an axis, in sheet pixels.
fn extremos(a: Ancla, h: &Hoja, vertical: bool) -> (f64, f64) {
    let p = |p: &Punto| {
        let (e, i, d) = if vertical { (&h.alto, p.fila, p.dy) } else { (&h.ancho, p.col, p.dx) };
        e.pos(i) + d.clamp(0., e.tam(i))
    };
    match &a {
        Ancla::Dos(a, b) => (p(a), p(b)),
        Ancla::Una(a, w, al) => (p(a), p(a) + if vertical { *al } else { *w }),
    }
}

fn trazo(o: &mut Vec<Orden>, l: &Lado, a: (f32, f32), b: (f32, f32), px: f32) {
    let Some((t, color)) = l else { return };
    let (g, patron) = match t {
        Trazo::Fino | Trazo::Doble => (1., Patron::Continuo),
        Trazo::Medio => (2., Patron::Continuo),
        Trazo::Grueso => (3., Patron::Continuo),
        Trazo::Puntos => (1., Patron::Puntos),
        Trazo::Rayas => (1., Patron::Rayas),
    };
    let grosor = f32::max(g, px);
    let mut pon = |d: f32| {
        let (dx, dy) = if a.0 == b.0 { (d, 0.) } else { (0., d) };
        o.push(Orden::Linea { x0: a.0 + dx, y0: a.1 + dy, x1: b.0 + dx, y1: b.1 + dy, grosor, color: *color, patron });
    };
    if *t == Trazo::Doble {
        pon(-1.);
        pon(1.);
    } else {
        pon(0.);
    }
}

struct AspectoTabla {
    fondo: Option<u32>,
    letra: Option<u32>,
    negrita: bool,
    lineas: Option<u32>,
}
/// Approximate look of the built-in table styles.
fn tabla(h: &Hoja, f: u32, c: u32) -> Option<AspectoTabla> {
    let t = h.tablas.iter().find(|t| t.rango.contiene(f, c))?;
    let (i, color) = t.estilo?;
    let cab = t.cabecera && f == t.rango.f0;
    let tot = t.totales && f == t.rango.f1;
    let franja = t.franjas && !cab && !tot && (f - t.rango.f0 - t.cabecera as u32) % 2 == 0;
    let claro = |k| Some(mezclar(color, 0xFFFFFF, k));
    Some(match i {
        Intensidad::Clara => AspectoTabla {
            fondo: franja.then(|| claro(0.8)).flatten(),
            letra: None,
            negrita: cab || tot,
            lineas: (cab || tot).then_some(color),
        },
        Intensidad::Media => AspectoTabla {
            fondo: if cab { Some(color) } else if franja { claro(0.8) } else { None },
            letra: cab.then_some(0xFFFFFF),
            negrita: cab || tot,
            lineas: claro(0.6),
        },
        Intensidad::Oscura => AspectoTabla {
            fondo: if cab { Some(mezclar(color, 0, 0.6)) } else if franja { Some(mezclar(color, 0, 0.25)) } else { Some(color) },
            letra: Some(0xFFFFFF),
            negrita: cab || tot,
            lineas: None,
        },
    })
}
