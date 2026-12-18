//! Slide sorter: every slide as a thumbnail, to reorder by dragging. The master view, which
//! edits on the normal canvas, has its own module (`patron`).
use super::mas::Modo;
use super::*;

/// Where the grid of thumbnails was drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::interfaz) struct Rejilla {
    pub x0: f32,
    pub y0: f32,
    pub cw: f32,
    pub rh: f32,
    pub tw: f32,
    pub th: f32,
    pub n: usize,
    pub desp: f32,
    pub area: Caja,
}
const ANCHO_CELDA: f32 = 250.;

impl VistaLaminas {
    /// The sorter or the master instead of the normal view.
    pub(super) fn pintar_modo(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, area: Caja, e: f32, t: &Tema) {
        let [x, y, w, h] = area;
        // Nothing else of the normal view answers while this is shown.
        self.sitio = Sitio { panel: [x, y, 0., h], lienzo: area, notas: [x, y + h, w, 0.], ox: x, oy: y, k: 0., mini: (0., 0.), paso: 0. };
        l.rect(x * e, y * e, w * e, h * e, t.fondo);
        self.pintar_rejilla(l, pintor, f, area, e, t);
    }
    fn medir_rejilla(&mut self, area: Caja) {
        let [x, y, w, h] = area;
        let (sw, sh) = self.medidas();
        let n = ((w - 20.) / ANCHO_CELDA).floor().max(1.) as usize;
        let cw = (w - 20.) / n as f32;
        let tw = (cw - 36.).max(20.);
        let th = tw * sh / sw.max(1.);
        let rh = th + 40.;
        let filas = self.num().div_ceil(n);
        let r = &mut self.extra.rejilla;
        r.desp = r.desp.min((filas as f32 * rh + 20. - h).max(0.)).max(0.);
        (r.x0, r.y0, r.cw, r.rh, r.tw, r.th, r.n, r.area) = (x + 10., y + 14., cw, rh, tw, th, n, area);
    }
    /// Top left corner of a slide's thumbnail.
    fn sitio_mini(&self, i: usize) -> (f32, f32) {
        let r = &self.extra.rejilla;
        let (f, c) = (i / r.n.max(1), i % r.n.max(1));
        (r.x0 + c as f32 * r.cw + (r.cw - r.tw) / 2., r.y0 + f as f32 * r.rh - r.desp)
    }
    fn pintar_rejilla(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, area: Caja, e: f32, t: &Tema) {
        self.medir_rejilla(area);
        let r = self.extra.rejilla;
        let (wp, hp) = ((r.tw * e).round() as usize, (r.th * e).round() as usize);
        if self.minis_ancho != (wp, hp) {
            self.minis.clear();
            self.minis_ancho = (wp, hp);
        }
        let [_, y, _, h] = area;
        l.meter_recorte(area[0] * e, y * e, area[2] * e, h * e);
        let cara = f.buscar("Carlito", false, false);
        let mut o = vec![];
        let n = self.num();
        let primero = ((r.desp - 14.) / r.rh).floor().max(0.) as usize * r.n;
        let mut vistas = vec![];
        for i in primero..n {
            let (tx, ty) = self.sitio_mini(i);
            if ty > y + h {
                break;
            }
            let ver = self.ver(i);
            vistas.push(ver);
            if !self.minis.contains_key(&ver) {
                if let Some(p) = self.pagina(i, f) {
                    self.minis.insert(ver, Mapa::de(&p, wp, hp, 0xFFFFFF, pintor));
                }
            }
            if i == self.actual {
                l.rect((tx - 4.) * e, (ty - 4.) * e, (r.tw + 8.) * e, (r.th + 8.) * e, t.acento);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (r.tw + 2.) * e, (r.th + 2.) * e, t.linea);
            }
            if let Some(m) = self.minis.get(&ver) {
                l.volcar((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let oculta = self.oculta(i);
            if oculta {
                l.velo(tx * e, ty * e, r.tw * e, r.th * e, t.barra, 0.55);
            }
            let num = f.formar(&cara, &(i + 1).to_string());
            let color = if i == self.actual { t.acento } else if oculta { t.tenue } else { t.texto };
            o.push(Orden::Texto { x: tx + (r.tw - num.ancho * 13.) / 2., y: ty + r.th + 20., tam: 13., color, forma: num, giro: 0. });
        }
        if let Gesto::Mini { a, movida: true, .. } = self.gesto {
            let (tx, ty) = if a < n { self.sitio_mini(a) } else { self.sitio_mini(n - 1) };
            let x = if a < n { tx - (r.cw - r.tw) / 4. - 1.5 } else { tx + r.tw + (r.cw - r.tw) / 4. - 1.5 };
            o.push(Orden::Rect { x, y: ty - 4., w: 3., h: r.th + 8., color: t.acento });
        }
        pintor.pintar(l, &o, e, 0., 0.);
        l.sacar_recorte();
        // Only what is in view stays drawn when there are many.
        if self.minis.len() > 3 * vistas.len() + 32 {
            self.minis.retain(|v, _| vistas.contains(v));
        }
    }
    /// Slide under the mouse in the sorter.
    pub(in crate::interfaz) fn mini_rejilla(&self, x: f32, y: f32) -> Option<usize> {
        let r = &self.extra.rejilla;
        if !dentro(r.area, x, y) || r.rh <= 0. {
            return None;
        }
        let f = ((y - r.y0 + r.desp) / r.rh).floor();
        let c = ((x - r.x0) / r.cw).floor();
        if f < 0. || c < 0. || c as usize >= r.n {
            return None;
        }
        let i = f as usize * r.n + c as usize;
        let (tx, ty) = self.sitio_mini(i);
        (i < self.num() && x >= tx - 4. && x <= tx + r.tw + 4. && y >= ty - 4. && y <= ty + r.th + 4.).then_some(i)
    }
    /// Gap between thumbnails nearest to the mouse, to drop one.
    fn hueco_rejilla(&self, x: f32, y: f32) -> usize {
        let r = &self.extra.rejilla;
        let f = ((y - r.y0 + r.desp) / r.rh).floor().max(0.) as usize;
        let c = ((x - r.x0) / r.cw + 0.5).floor().clamp(0., r.n as f32) as usize;
        (f * r.n + c).min(self.num())
    }
}

impl App {
    fn modo_laminas(&mut self) -> Option<Modo> {
        self.laminas().map(|v| v.extra.modo).filter(|m| !matches!(m, Modo::Normal | Modo::NotesPage))
    }
    /// Mouse down in the sorter or master. None if the normal view should answer.
    pub(super) fn pulsar_modo(&mut self, x: f32, y: f32, veces: u32) -> Option<()> {
        let modo = self.modo_laminas()?;
        if modo == Modo::Patron {
            return self.pulsar_patron(x, y);
        }
        if modo == Modo::Outline {
            return self.outline_click(x, y);
        }
        let v = self.laminas()?;
        if let Some(i) = v.mini_rejilla(x, y) {
            if let Err(e) = v.ir(i) {
                self.anotar(e);
                return Some(());
            }
            let v = self.laminas()?;
            if veces >= 2 {
                v.extra.modo = Modo::Normal;
                return Some(());
            }
            v.gesto = Gesto::Mini { de: i, a: i, movida: false };
            self.arrastre = Arrastre::Proyector;
        }
        Some(())
    }
    pub(super) fn arrastrar_modo(&mut self, x: f32, y: f32) -> Option<(bool, Cursor)> {
        self.modo_laminas().filter(|m| *m == Modo::Clasificador)?;
        let quieto = (x - self.pulsado.0).abs() < 4. && (y - self.pulsado.1).abs() < 4.;
        let v = self.laminas()?;
        if let Gesto::Mini { de, movida, .. } = v.gesto {
            let a = v.hueco_rejilla(x, y);
            v.gesto = Gesto::Mini { de, a, movida: movida || !quieto };
            // Near the edges, the grid scrolls.
            let r = v.extra.rejilla;
            if y < r.area[1] + 20. {
                v.extra.rejilla.desp -= 12.;
            } else if y > r.area[1] + r.area[3] - 20. {
                v.extra.rejilla.desp += 12.;
            }
            return Some((true, Cursor::Mano));
        }
        Some((false, Cursor::Flecha))
    }
    pub(super) fn rueda_modo(&mut self, dx: f64, dy: f64) -> Option<()> {
        if self.modo_laminas()? == Modo::Patron {
            self.rueda_patron(dx, dy);
            return Some(());
        }
        if self.outline_wheel(dy).is_some() {
            return Some(());
        }
        let v = self.laminas()?;
        v.extra.rejilla.desp = (v.extra.rejilla.desp + dy as f32).max(0.);
        Some(())
    }
    pub(super) fn tecla_modo(&mut self, k: Tecla) -> Option<bool> {
        let modo = self.modo_laminas()?;
        if modo == Modo::Outline {
            return Some(false);
        }
        if modo == Modo::Patron {
            return self.tecla_patron(k);
        }
        let v = self.laminas()?;
        let (n, i, c) = (v.num(), v.actual, v.extra.rejilla.n.max(1));
        let ir = match k {
            Tecla::Izq => Some(i.saturating_sub(1)),
            Tecla::Der => Some(i + 1),
            Tecla::Arr => Some(i.saturating_sub(c)),
            Tecla::Aba => Some(i + c),
            Tecla::Inicio => Some(0),
            Tecla::Fin => Some(n.saturating_sub(1)),
            _ => None,
        };
        if let Some(j) = ir {
            let j = j.min(n.saturating_sub(1));
            if let Err(e) = v.ir(j) {
                self.anotar(e);
            }
            // The chosen one in view.
            let v = self.laminas()?;
            let (_, ty) = v.sitio_mini(j);
            let r = v.extra.rejilla;
            if ty < r.area[1] {
                v.extra.rejilla.desp -= r.area[1] - ty + 14.;
            } else if ty + r.rh > r.area[1] + r.area[3] {
                v.extra.rejilla.desp += ty + r.rh - r.area[1] - r.area[3];
            }
            return Some(true);
        }
        match k {
            Tecla::Esc | Tecla::Intro => v.extra.modo = Modo::Normal,
            Tecla::Supr | Tecla::Borrar => {
                self.op_proyector(Op::Eliminar);
            }
            _ => return Some(false),
        }
        Some(true)
    }
    /// Right click in the sorter: the slide's menu.
    pub(super) fn menu_modo(&mut self, x: f32, y: f32) -> Option<()> {
        let modo = self.modo_laminas()?;
        if modo == Modo::Outline {
            return Some(());
        }
        if modo == Modo::Patron {
            // On the canvas, the normal menu; in the panel, none.
            return self.laminas().filter(|v| dentro(v.sitio.panel, x, y)).map(|_| ());
        }
        let v = self.laminas()?;
        let Some(i) = v.mini_rejilla(x, y) else { return Some(()) };
        let _ = v.ir(i);
        let oculta = v.oculta(i);
        let o = vec![
            op("Diapositiva nueva", "Ctrl+M", Accion::Proyector(Op::MenuNueva)),
            op("Duplicar", "Ctrl+D", Accion::Proyector(Op::Duplicar)),
            op("Eliminar", "Supr", Accion::Proyector(Op::Eliminar)),
            op(if oculta { "Mostrar" } else { "Ocultar" }, "", Accion::Proyector(Op::Ocultar)),
            raya(),
            op("Presentar desde aquí", "Mayús+F5", Accion::PresentarAqui),
        ];
        self.pos_menu = (x, y);
        self.abrir_menu(x, y, o);
        Some(())
    }
}
