//! Presentaciones: verlas y pasarlas a pantalla completa.
use super::*;

/// Presentación en marcha.
pub(super) struct Pase {
    pestana: u64,
    /// Las que se enseñan, sin las ocultas.
    orden: Vec<usize>,
    i: usize,
}

impl Pase {
    pub(super) fn al_final(&self) -> bool {
        self.i >= self.orden.len()
    }
}

impl App {
    pub(super) fn es_presentacion(&self) -> bool {
        matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_some())
    }
    pub(super) fn poner_laminas(&mut self, i: usize, p: presentacion::Presentacion) {
        self.pestanas[i].recargando = false;
        let datos = crate::vista_word::Laminas { ocultas: p.ocultas, notas: p.notas };
        let v = match &mut self.pestanas[i].vista {
            Vista::Word(v) => {
                v.actualizar(p.paginas);
                v
            }
            v => {
                *v = Vista::Word(Box::new(VistaWord::nueva(p.paginas)));
                let Vista::Word(v) = v else { return };
                v
            }
        };
        v.laminas = Some(datos);
        v.no_editable = Some("Las presentaciones se pueden ver, presentar y exportar, pero no editar".into());
    }
    /// Notas de la diapositiva que se ve, si tiene.
    pub(super) fn notas_actuales(&self) -> Option<&str> {
        let Some(Vista::Word(v)) = self.vista() else { return None };
        v.laminas.as_ref()?.notas.get(v.pagina_actual()).map(String::as_str).filter(|s| !s.is_empty())
    }
    pub(super) fn pintar_notas(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(s) = self.notas_actuales().filter(|_| self.ver_notas).map(str::to_string) else { return };
        let [x, y, w, h] = self.contenido;
        let cara = self.fuentes.buscar("Carlito", false, false);
        let tr = [crate::texto::Tramo { texto: s, cara, tam: 15., color: t.texto, subrayado: false, tachado: false, sube: 0. }];
        let tope = h * 0.4;
        let ls = crate::texto::componer(&tr, Some((w - 24.).max(50.)), tope, &mut self.fuentes);
        let al = (ls.iter().map(|l| l.alto()).sum::<f32>() + 16.).min(tope);
        let y0 = y + h - al;
        o.push(Orden::Rect { x, y: y0, w, h: al, color: t.barra });
        o.push(Orden::Rect { x, y: y0, w, h: 1., color: t.linea });
        o.push(Orden::Recorte { x, y: y0, w, h: al });
        let mut yy = y0 + 8.;
        for l in ls {
            l.pintar(&tr, x + 12., yy + l.asc, o);
            yy += l.alto();
        }
        o.push(Orden::FinRecorte);
    }
    /// Empieza por la primera o por la que se ve.
    pub(super) fn presentar(&mut self, desde_aqui: bool) -> Option<Orden2> {
        let p = self.pestanas.get(self.actual)?;
        let Vista::Word(v) = &p.vista else { return None };
        let l = v.laminas.as_ref()?;
        let orden: Vec<usize> = (0..v.paginas.len()).filter(|i| !l.ocultas.get(*i).copied().unwrap_or(false)).collect();
        if orden.is_empty() || p.leyendo {
            return None;
        }
        let i = if desde_aqui { orden.iter().position(|i| *i >= v.pagina_actual()).unwrap_or(0) } else { 0 };
        (self.menu, self.destino, self.ayuda) = (None, None, None);
        self.pase = Some(Pase { pestana: p.id, orden, i });
        Some(Orden2::Completa(true))
    }
    pub(super) fn acabar_pase(&mut self) -> Option<Orden2> {
        let p = self.pase.take()?;
        let i = *p.orden.get(p.i.min(p.orden.len() - 1))?;
        if let Some(Vista::Word(v)) = self.pestanas.iter_mut().find(|x| x.id == p.pestana).map(|p| &mut p.vista) {
            v.ir_a_pagina(i);
        }
        Some(Orden2::Completa(false))
    }
    pub(super) fn mover_pase(&mut self, d: i32) -> Option<Orden2> {
        let p = self.pase.as_mut()?;
        let n = p.i as i64 + d as i64;
        // Tras la última hay una pantalla en negro, y después se sale.
        if n > p.orden.len() as i64 {
            return self.acabar_pase();
        }
        p.i = n.max(0) as usize;
        None
    }
    pub(super) fn tecla_pase(&mut self, k: Tecla) -> Option<Orden2> {
        match k {
            Tecla::Esc | Tecla::F5 => return self.acabar_pase(),
            Tecla::Der | Tecla::Aba | Tecla::AvPag | Tecla::Intro | Tecla::Letra(' ' | 'n') => return self.mover_pase(1),
            Tecla::Izq | Tecla::Arr | Tecla::RePag | Tecla::Borrar | Tecla::Letra('p') => return self.mover_pase(-1),
            Tecla::Inicio => self.pase.as_mut()?.i = 0,
            Tecla::Fin => {
                let p = self.pase.as_mut()?;
                p.i = p.orden.len() - 1;
            }
            _ => {}
        }
        None
    }
    /// Pinta la diapositiva en marcha. Falso si ya no se puede.
    pub(super) fn pintar_pase(&mut self, l: &mut Lienzo, w: usize, h: usize, e: f32) -> bool {
        let Some(p) = &self.pase else { return false };
        let Some(Vista::Word(v)) = self.pestanas.iter().find(|x| x.id == p.pestana).map(|p| &p.vista) else { return false };
        let (w, h) = (w as f32, h as f32);
        l.rect(0., 0., w, h, 0);
        match p.orden.get(p.i).map(|i| v.paginas.get(*i)) {
            Some(Some(g)) => {
                let k = (w / g.ancho).min(h / g.alto);
                let (x, y) = (((w - g.ancho * k) / 2.).round(), ((h - g.alto * k) / 2.).round());
                l.meter_recorte(x, y, g.ancho * k, g.alto * k);
                self.pintor.pintar(l, &g.ordenes, k, x, y);
                l.sacar_recorte();
            }
            // El archivo ha cambiado y ahora es más corto.
            Some(None) => return false,
            None => {
                let mut o = vec![];
                self.rotulo(&mut o, "Fin de la presentación. Pulsa para salir.", w / e / 2., 24., 15., 0xB0B0B0, true);
                self.pintor.pintar(l, &o, e, 0., 0.);
            }
        }
        true
    }
}
