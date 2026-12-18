//! Presentaciones a pantalla completa, con las transiciones mezclando dos imágenes ya dibujadas.
use super::proyector::{Mapa, VistaLaminas};
use super::*;
use presentacion::transicion::{Dir, Tipo, Transicion};
use std::time::Instant;

/// Presentación en marcha.
pub(super) struct Pase {
    pestana: u64,
    /// Las que se enseñan, sin las ocultas.
    orden: Vec<usize>,
    i: usize,
    /// Transición en curso: de qué posición del orden viene.
    paso: Option<Paso>,
}
struct Paso {
    de: usize,
    t: Transicion,
    /// Las dos imágenes y cuándo empezó, al pintar la primera vez.
    mapas: Option<(Mapa, Mapa, Instant)>,
}

impl Pase {
    pub(super) fn al_final(&self) -> bool {
        self.i >= self.orden.len()
    }
}

impl App {
    pub(super) fn es_presentacion(&self) -> bool {
        matches!(self.vista(), Some(Vista::Laminas(_)))
    }
    /// En las presentaciones las notas van siempre debajo, en su panel.
    pub(super) fn notas_actuales(&self) -> Option<&str> {
        None
    }
    pub(super) fn pintar_notas(&mut self, _o: &mut [Orden], _t: &Tema) {}
    /// Hay una transición a medias: hay que seguir pintando.
    pub(super) fn animando(&self) -> bool {
        self.pase.as_ref().is_some_and(|p| p.paso.is_some())
    }
    /// Empieza por la primera o por la que se ve.
    pub(super) fn presentar(&mut self, desde_aqui: bool) -> Option<Orden2> {
        let p = self.pestanas.get_mut(self.actual)?;
        let (id, leyendo) = (p.id, p.leyendo);
        let Vista::Laminas(v) = &mut p.vista else { return None };
        if let Err(e) = v.dejar_notas() {
            p.nota = Some(e);
        }
        v.dejar_texto();
        let orden: Vec<usize> = (0..v.num()).filter(|i| !v.oculta(*i)).collect();
        if orden.is_empty() || leyendo {
            return None;
        }
        let i = if desde_aqui { orden.iter().position(|i| *i >= v.actual).unwrap_or(0) } else { 0 };
        (self.menu, self.destino, self.ayuda) = (None, None, None);
        self.pase = Some(Pase { pestana: id, orden, i, paso: None });
        Some(Orden2::Completa(true))
    }
    pub(super) fn acabar_pase(&mut self) -> Option<Orden2> {
        let p = self.pase.take()?;
        let i = *p.orden.get(p.i.min(p.orden.len() - 1))?;
        if let Some(Vista::Laminas(v)) = self.pestanas.iter_mut().find(|x| x.id == p.pestana).map(|p| &mut p.vista) {
            let _ = v.ir(i);
        }
        Some(Orden2::Completa(false))
    }
    fn vista_pase(&mut self) -> Option<&mut VistaLaminas> {
        let id = self.pase.as_ref()?.pestana;
        match &mut self.pestanas.iter_mut().find(|x| x.id == id)?.vista {
            Vista::Laminas(v) => Some(v),
            _ => None,
        }
    }
    pub(super) fn mover_pase(&mut self, d: i32) -> Option<Orden2> {
        let p = self.pase.as_ref()?;
        let n = p.i as i64 + d as i64;
        // Tras la última hay una pantalla en negro, y después se sale.
        if n > p.orden.len() as i64 {
            return self.acabar_pase();
        }
        let (de, a) = (p.i, n.max(0) as usize);
        // Solo al avanzar, como en PowerPoint.
        let t = match p.orden.get(a).copied() {
            Some(k) if d > 0 && de < p.orden.len() => self.vista_pase().map(|v| v.transicion(k)),
            _ => None,
        };
        let p = self.pase.as_mut()?;
        p.i = a;
        p.paso = t.filter(|t| t.tipo != Tipo::Ninguna && t.ms > 0).map(|t| Paso { de, t, mapas: None });
        None
    }
    pub(super) fn tecla_pase(&mut self, k: Tecla) -> Option<Orden2> {
        match k {
            Tecla::Esc | Tecla::F5 => return self.acabar_pase(),
            Tecla::Der | Tecla::Aba | Tecla::AvPag | Tecla::Intro | Tecla::Letra(' ' | 'n') => return self.mover_pase(1),
            Tecla::Izq | Tecla::Arr | Tecla::RePag | Tecla::Borrar | Tecla::Letra('p') => return self.mover_pase(-1),
            Tecla::Inicio => {
                let p = self.pase.as_mut()?;
                (p.i, p.paso) = (0, None);
            }
            Tecla::Fin => {
                let p = self.pase.as_mut()?;
                (p.i, p.paso) = (p.orden.len() - 1, None);
            }
            _ => {}
        }
        None
    }
    /// Una diapositiva del pase dibujada a pantalla completa.
    fn mapa_pase(&mut self, k: usize, w: usize, h: usize) -> Option<Mapa> {
        let id = self.pase.as_ref()?.pestana;
        let f = &mut self.fuentes;
        let Vista::Laminas(v) = &mut self.pestanas.iter_mut().find(|x| x.id == id)?.vista else { return None };
        let g = v.pagina(k, f)?;
        Some(Mapa::de(&g, w, h, 0, &mut self.pintor))
    }
    /// Pinta la diapositiva en marcha. Falso si ya no se puede.
    pub(super) fn pintar_pase(&mut self, l: &mut Lienzo, w: usize, h: usize, e: f32) -> bool {
        if self.vista_pase().is_none() {
            return false;
        }
        let Some(p) = &self.pase else { return false };
        let actual = p.orden.get(p.i).copied();
        let de = p.paso.as_ref().map(|x| p.orden.get(x.de).copied());
        // Transición: las dos imágenes se preparan una vez y luego solo se mezclan.
        if let (Some(de), Some(a)) = (de, actual) {
            if self.pase.as_ref().is_some_and(|p| p.paso.as_ref().is_some_and(|x| x.mapas.is_none())) {
                let m0 = match de {
                    Some(k) => self.mapa_pase(k, w, h),
                    None => Some(Mapa { w, h, px: vec![0; w * h] }),
                };
                let m1 = self.mapa_pase(a, w, h);
                let x = self.pase.as_mut().and_then(|p| p.paso.as_mut());
                match (m0, m1, x) {
                    (Some(m0), Some(m1), Some(x)) => x.mapas = Some((m0, m1, Instant::now())),
                    _ => {
                        if let Some(p) = self.pase.as_mut() {
                            p.paso = None;
                        }
                    }
                }
            }
            let terminado = match self.pase.as_ref().and_then(|p| p.paso.as_ref()) {
                Some(Paso { t, mapas: Some((m0, m1, t0)), .. }) => {
                    let k = (t0.elapsed().as_secs_f32() * 1000. / t.ms.max(1) as f32).min(1.);
                    fotograma(l, m0, m1, t, k);
                    k >= 1.
                }
                _ => true,
            };
            if !terminado {
                return true;
            }
            if let Some(p) = self.pase.as_mut() {
                p.paso = None;
            }
        }
        let (wf, hf) = (w as f32, h as f32);
        l.rect(0., 0., wf, hf, 0);
        match actual {
            Some(k) => {
                let id = self.pase.as_ref().map_or(0, |p| p.pestana);
                let f = &mut self.fuentes;
                let g = match self.pestanas.iter_mut().find(|x| x.id == id).map(|p| &mut p.vista) {
                    Some(Vista::Laminas(v)) => v.pagina(k, f),
                    _ => None,
                };
                // El archivo ha cambiado y ahora es más corto.
                let Some(g) = g else { return false };
                let s = (wf / g.ancho).min(hf / g.alto);
                let (x, y) = (((wf - g.ancho * s) / 2.).round(), ((hf - g.alto * s) / 2.).round());
                l.meter_recorte(x, y, g.ancho * s, g.alto * s);
                self.pintor.pintar(l, &g.ordenes, s, x, y);
                l.sacar_recorte();
            }
            None => {
                let mut o = vec![];
                self.rotulo(&mut o, "Fin de la presentación. Pulsa para salir.", wf / e / 2., 24., 15., 0xB0B0B0, true);
                self.pintor.pintar(l, &o, e, 0., 0.);
            }
        }
        true
    }
}

/// Un fotograma de la transición, con `k` de 0 a 1.
pub(super) fn fotograma(l: &mut Lienzo, m0: &Mapa, m1: &Mapa, t: &Transicion, k: f32) {
    let (w, h) = (m0.w as f32, m0.h as f32);
    // Lo que entra se mueve hacia `dir`: viene del lado contrario.
    let (ux, uy) = match t.dir {
        Dir::Izq => (-1., 0.),
        Dir::Der => (1., 0.),
        Dir::Arr => (0., -1.),
        Dir::Aba => (0., 1.),
    };
    let en = |k: f32| ((ux * w * k).round() as i32, (uy * h * k).round() as i32);
    match t.tipo {
        Tipo::Desvanecer | Tipo::Ninguna => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            l.mezclar(0, 0, m1.w, m1.h, &m1.px, k);
        }
        Tipo::Empujar => {
            let (a, b) = (en(k), en(k - 1.));
            l.rect(0., 0., w, h, 0);
            l.volcar(a.0, a.1, m0.w, m0.h, &m0.px);
            l.volcar(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Tipo::Cubrir => {
            let b = en(k - 1.);
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            l.volcar(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Tipo::Barrido => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            // Se descubre desde el lado del que viene.
            let (x, y, cw, ch) = match t.dir {
                Dir::Izq => (w * (1. - k), 0., w * k, h),
                Dir::Der => (0., 0., w * k, h),
                Dir::Arr => (0., h * (1. - k), w, h * k),
                Dir::Aba => (0., 0., w, h * k),
            };
            l.meter_recorte(x, y, cw, ch);
            l.volcar(0, 0, m1.w, m1.h, &m1.px);
            l.sacar_recorte();
        }
    }
}
