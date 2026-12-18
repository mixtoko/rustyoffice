//! What the styles panel, the navigator and the floating objects need from the open document,
//! and the whole layout in another thread after a change that touches everything (a style).
use super::*;
use std::sync::mpsc;

/// Documents shorter than this are laid out again at once: it takes less than a frame.
const FONDO_DESDE: usize = 40;
/// Changes kept for the navigator; with more, it is rebuilt.
const MAX_CAMBIOS: usize = 64;

/// Layout being made in another thread, and changes not yet seen by the navigator.
#[derive(Default)]
pub(super) struct Fondo {
    rx: Option<mpsc::Receiver<(Vec<Pagina>, maquetacion::Hitos)>>,
    cambios: Vec<(usize, usize)>,
    /// The navigator has to be built again.
    todo: bool,
    /// The navigator has seen this editor.
    visto: bool,
}
impl Fondo {
    pub(super) fn cambio(&mut self, c: Cambio) {
        // Any other change makes the pending layout useless (the next one is done here).
        self.rx = None;
        match c {
            Cambio::Nada => {}
            Cambio::Parrafo(s, b) if self.cambios.len() < MAX_CAMBIOS => {
                if !self.cambios.contains(&(s, b)) {
                    self.cambios.push((s, b))
                }
            }
            _ => self.todo = true,
        }
    }
}

/// Changes since the navigator last looked.
pub enum CambiosNav {
    Ninguno,
    Todo,
    Bloques(Vec<(usize, usize)>),
}

/// An object as it is on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjetoVisto {
    /// `w:drawing` element.
    pub id: u32,
    pub sitio: Sitio,
    pub flotante: bool,
    pub pag: usize,
    /// Box on the page, in points.
    pub caja: [f32; 4],
}

impl VistaWord {
    pub fn con_ed<T>(&self, f: impl FnOnce(&Editor) -> T) -> Option<T> {
        self.edita.as_ref().map(|e| f(&e.ed))
    }
    pub fn con_ed_mut<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        self.edita.as_mut().map(|e| f(&mut e.ed))
    }
    pub fn sitio_cursor(&self) -> Option<Sitio> {
        self.seleccion().ok().map(|s| s.1)
    }
    /// Puts the cursor there, with the line near the top of the window.
    pub fn ir_a(&mut self, s: Sitio) {
        self.cursor_movido();
        self.sel = self.posicion_de(s).map(|p| (p, p));
        let Some((_, b)) = self.sel else { return };
        let Some(t) = self.paginas.get(b.pag).and_then(|g| g.textos.get(b.txt)) else { return };
        let y = self.arriba(b.pag) + (t.y * self.k()) as f64;
        self.ir(true, y - self.area[3] as f64 * 0.2);
    }
    /// Changes the navigator has not seen yet.
    pub fn cambios_nav(&mut self) -> CambiosNav {
        let Some(e) = &mut self.edita else { return CambiosNav::Ninguno };
        let f = &mut e.fondo;
        let r = if f.todo || !f.visto {
            CambiosNav::Todo
        } else if f.cambios.is_empty() {
            CambiosNav::Ninguno
        } else {
            CambiosNav::Bloques(std::mem::take(&mut f.cambios))
        };
        (f.todo, f.visto) = (false, true);
        f.cambios.clear();
        r
    }

    // ---------- Objects ----------

    fn visto(&self, pag: usize, o: &maquetacion::ObjetoPag) -> Option<ObjetoVisto> {
        let e = self.edita.as_ref()?;
        let sitio = Sitio { p: o.sale.p, i: o.sale.ini };
        let id = e.ed.objeto_en(sitio)?;
        Some(ObjetoVisto { id, sitio, flotante: o.flotante, pag, caja: o.caja })
    }
    /// Object under a point of the window; the ones in front first.
    pub fn objeto_en_punto(&self, x: f32, y: f32) -> Option<ObjetoVisto> {
        let (pag, px, py) = self.en_pagina(x, y)?;
        let g = self.paginas.get(pag)?;
        g.objetos.iter().rev().filter(|o| o.sale.p != 0 && dentro_caja(o.caja, px, py, 0.)).find_map(|o| self.visto(pag, o))
    }
    /// Where an object is now, after the pages were laid out again.
    pub fn buscar_objeto(&self, id: u32, cerca: usize) -> Option<ObjetoVisto> {
        let n = self.paginas.len();
        // From the page where it was, outwards.
        (0..n).flat_map(|d| [cerca.checked_sub(d), (d > 0).then_some(cerca + d)]).flatten().filter(|p| *p < n).take(n).find_map(|pag| self.paginas[pag].objetos.iter().filter(|o| o.sale.p != 0).find_map(|o| self.visto(pag, o).filter(|v| v.id == id)))
    }
    /// Box of the window for a box of a page.
    pub fn a_pantalla(&self, pag: usize, c: [f32; 4]) -> Caja {
        if pag >= self.paginas.len() {
            return [0.; 4];
        }
        let (ox, oy) = self.origen(pag);
        let k = self.k();
        [ox + c[0] * k, oy + c[1] * k, c[2] * k, c[3] * k]
    }
    pub fn escala(&self) -> f32 {
        self.k()
    }
    /// Page and point (in points) under a point of the window.
    pub fn en_la_pagina(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        self.en_pagina(x, y)
    }
    /// Editable paragraph next to a point, and the top of its first line on that page.
    pub fn parrafo_en(&self, x: f32, y: f32) -> Option<(Sitio, f32)> {
        let (pag, px, py) = self.en_pagina(x, y)?;
        let g = self.paginas.get(pag)?;
        // Not the text inside shapes and text boxes.
        let fuera = |t: &TextoPag| !g.objetos.iter().any(|o| dentro_caja(o.caja, t.x + t.w / 2., t.y + t.h / 2., 0.));
        let lejos = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let (txt, t) = g.textos.iter().enumerate().filter(|t| t.1.sale.p != 0 && fuera(t.1)).min_by(|(_, a), (_, b)| {
            let d = |t: &TextoPag| lejos(py, t.y, t.h) * 100. + lejos(px, t.x, t.w);
            d(a).total_cmp(&d(b))
        })?;
        let p = Pos { pag, txt, byte: self.byte_en(t, px) };
        let s = self.sitio(p)?;
        let arriba = g.textos.iter().filter(|t| t.sale.p == s.p).map(|t| t.y).fold(f32::MAX, f32::min);
        Some((s, arriba))
    }
    /// Where the cursor is: from the left edge of its page and from the top of its paragraph.
    pub fn punto_cursor(&self) -> Option<(f32, f32)> {
        let (pag, c) = self.cursor()?;
        let p = self.sitio_cursor()?.p;
        let arriba = self.paginas[pag].textos.iter().filter(|t| t.sale.p == p).map(|t| t.y).fold(f32::MAX, f32::min);
        Some((c[0], c[1] - arriba.min(c[1])))
    }
    /// Puts the cursor next to an object, so that the changes have a place to come back to.
    pub fn cursor_en(&mut self, s: Sitio) {
        self.cursor_movido();
        self.sel = self.posicion_de(s).map(|p| (p, p));
    }

    // ---------- Layout in another thread ----------

    /// Like `editar`, but if everything has to be laid out again in a long document, the visible
    /// pages are laid out at once and the rest in another thread; `despertar` is called when it
    /// is ready (then `recibir_fondo`).
    pub fn editar_fondo(&mut self, f: &mut Fuentes, op: impl FnOnce(&mut Editor, Seleccion) -> Result<Seleccion, String>, despertar: impl FnOnce() + Send + 'static) -> Result<(), String> {
        let s = match self.seleccion() {
            Ok(s) => s,
            Err(_) => {
                let i = self.edita.as_ref().ok_or("sin editor")?.ed.inicio();
                (i, i)
            }
        };
        let e = self.edita.as_mut().ok_or("sin editor")?;
        (e.columna, e.pendiente) = (None, vec![]);
        let r = op(&mut e.ed, s)?;
        if e.ed.cambio_pendiente() != Cambio::Todo || self.paginas.len() < FONDO_DESDE {
            self.rehacer(f, r);
            return Ok(());
        }
        // What can be seen, at once, starting from the closest milestone.
        let desde = self.pagina_en(self.y);
        let mut hasta = desde;
        while hasta + 1 < self.paginas.len() && self.arriba(hasta + 1) < self.y + self.area[3] as f64 {
            hasta += 1;
        }
        let e = self.edita.as_mut().ok_or("sin editor")?;
        let c = e.ed.tomar_cambio();
        e.fondo.cambio(c);
        if let Some((d, v)) = maquetacion::vistazo(&e.ed.doc, f, desde, hasta - desde + 1, &e.hitos) {
            for (i, p) in v.into_iter().enumerate() {
                if let Some(x) = self.paginas.get_mut(d + i) {
                    *x = p;
                }
            }
        }
        // Until the whole layout arrives, the next change lays out everything here.
        e.hitos = Default::default();
        let doc = e.ed.doc.clone();
        let (tx, rx) = mpsc::channel();
        e.fondo.rx = Some(rx);
        std::thread::spawn(move || {
            // Its own fonts: the shapes cached here are not shared with the window.
            let mut f = Fuentes::default();
            let r = maquetacion::maquetar_editable(&doc, &mut f);
            drop(doc);
            if tx.send(r).is_ok() {
                despertar();
            }
        });
        self.sel = self.posicion_de(r.0).zip(self.posicion_de(r.1));
        Ok(())
    }
    /// Takes the whole layout if it is ready. Returns if anything changed.
    pub fn recibir_fondo(&mut self) -> bool {
        let Some(e) = &mut self.edita else { return false };
        let Some(Ok((p, h))) = e.fondo.rx.as_ref().map(|r| r.try_recv()) else { return false };
        e.fondo.rx = None;
        e.hitos = h;
        let s = self.seleccion().ok();
        self.poner_paginas(p);
        if let Some(s) = s {
            self.sel = self.posicion_de(s.0).zip(self.posicion_de(s.1));
        }
        self.desplazar(0., 0.);
        true
    }
    /// A layout is being made in another thread.
    pub fn en_fondo(&self) -> bool {
        self.edita.as_ref().is_some_and(|e| e.fondo.rx.is_some())
    }
}

fn dentro_caja(c: [f32; 4], x: f32, y: f32, m: f32) -> bool {
    x >= c[0] - m && x <= c[0] + c[2] + m && y >= c[1] - m && y <= c[1] + c[3] + m
}

/// A column edge of a table under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct BordeColumna {
    /// First paragraph of the table.
    pub p: u32,
    /// Edge, from 1 (the right of the first column).
    pub k: usize,
    /// Column edges, in points from the left of the table.
    pub bordes: Vec<f32>,
    /// Box of the table on the screen, and the scale.
    pub caja: [f32; 4],
    pub escala: f32,
}
impl VistaWord {
    /// The column edge of a table at a point of the screen, if there is one.
    pub fn borde_columna(&self, x: f32, y: f32) -> Option<BordeColumna> {
        self.edita.as_ref()?;
        let (pag, px, py) = self.en_pagina(x, y)?;
        let k = self.escala().max(0.01);
        let g = self.paginas.get(pag)?;
        g.tablas.iter().filter(|t| py >= t.caja[1] && py <= t.caja[1] + t.caja[3]).find_map(|t| {
            let i = t.bordes.iter().enumerate().skip(1).find(|(_, b)| (px - t.caja[0] - **b).abs() * k <= 3.)?.0;
            Some(BordeColumna { p: t.p, k: i, bordes: t.bordes.clone(), caja: self.a_pantalla(pag, t.caja), escala: k })
        })
    }
}
