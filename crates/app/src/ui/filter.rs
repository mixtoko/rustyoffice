//! Filter panel of a column: list of values with check boxes and a search box.
use super::*;
use ::hoja::{filtro::Opcion, Rango};

pub(super) struct Panel {
    pestana: u64,
    pub hoja: usize,
    pub col: u32,
    pub campo: Campo,
    sitio: (f32, f32),
    opciones: Vec<Opcion>,
    faltan: bool,
    /// First visible line.
    pub desde: usize,
}
const ANCHO: f32 = 270.;
const FILAS: usize = 10;

impl Panel {
    /// The ones that match the search.
    fn lista(&self) -> Vec<usize> {
        let q = self.campo.texto.trim().to_lowercase();
        self.opciones.iter().enumerate().filter(|(_, o)| q.is_empty() || o.texto.to_lowercase().contains(&q)).map(|(i, _)| i).collect()
    }
    pub fn rodar(&mut self, d: f64) {
        let max = self.lista().len().saturating_sub(FILAS) as i64;
        self.desde = (self.desde as i64 + d.signum() as i64 * 3).clamp(0, max) as usize;
    }
}

impl App {
    /// Sets or removes the filter on the data around the cursor.
    pub(super) fn alternar_filtro(&mut self) {
        let Some((hoja, r, (f, c))) = self.activa() else { return };
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        let z = match (&h.filtro, (r.f0, r.c0) == (r.f1, r.c1)) {
            (Some(_), _) => None,
            (None, true) => Some(hoja::bloque_entero(&h, f, c)),
            (None, false) => Some(Rango { f1: r.f1.min(h.usadas.0.max(1) - 1), c1: r.c1.min(h.usadas.1.max(1) - 1), ..r }),
        };
        self.editar(|e, v| e.filtrar(&mut v.libro, hoja, z));
    }
    pub(super) fn abrir_filtro(&mut self, col: u32) {
        if !self.poder_editar() {
            return;
        }
        let sitio = self.zonas.iter().find(|z| z.1 == Accion::MenuFiltro(col)).map_or(self.raton, |z| (z.0[0], z.0[1] + z.0[3] + 2.));
        let Some(v) = self.vista_hoja() else { return };
        let (hoja, Some(h)) = (v.idx, v.hoja()) else { return };
        let (opciones, faltan) = v.libro.opciones_filtro(&h, col);
        self.filtro = Some(Panel { pestana: self.pestanas[self.actual].id, hoja, col, campo: Campo::nuevo(""), sitio, opciones, faltan, desde: 0 });
    }
    pub(super) fn marcar_filtro(&mut self, cual: Option<usize>) {
        let Some(p) = &mut self.filtro else { return };
        match cual {
            Some(i) => {
                if let Some(o) = p.opciones.get_mut(i) {
                    o.visible = !o.visible;
                }
            }
            None => {
                // All the ones in the list, or none if they all already were.
                let v = p.lista();
                let si = !v.iter().all(|i| p.opciones[*i].visible);
                v.iter().for_each(|i| p.opciones[*i].visible = si);
            }
        }
    }
    pub(super) fn aceptar_filtro(&mut self) {
        let aqui = self.pestanas.get(self.actual).map(|p| p.id);
        let Some(p) = self.filtro.take().filter(|p| Some(p.pestana) == aqui) else { return };
        let mut ver: Vec<bool> = p.opciones.iter().map(|o| o.visible).collect();
        if !p.campo.texto.trim().is_empty() {
            // With a search typed, what was found is kept.
            let v: std::collections::HashSet<usize> = p.lista().into_iter().collect();
            ver.iter_mut().enumerate().for_each(|(i, x)| *x &= v.contains(&i));
        }
        if !ver.contains(&true) {
            self.anotar("No queda ningún valor elegido");
            self.filtro = Some(p);
            return;
        }
        if p.faltan && ver.contains(&false) && p.campo.texto.trim().is_empty() {
            self.anotar("Hay más de 10.000 valores distintos: busca los que quieras dejar");
            self.filtro = Some(p);
            return;
        }
        let v = ver.contains(&false).then(|| p.opciones.iter().zip(&ver).filter(|x| *x.1).map(|x| x.0.texto.clone()).collect());
        self.editar(|e, w| e.filtrar_columna(&mut w.libro, p.hoja, p.col, v));
    }
    pub(super) fn ordenar_filtro(&mut self, desc: bool) {
        let aqui = self.pestanas.get(self.actual).map(|p| p.id);
        let Some(p) = self.filtro.take().filter(|p| Some(p.pestana) == aqui) else { return };
        let Some(r) = self.vista_hoja().and_then(|v| v.hoja()).and_then(|h| h.filtro.as_ref().map(|g| g.rango)) else { return };
        let z = Rango { f0: r.f0 + 1, ..r };
        self.editar(|e, v| e.ordenar(&mut v.libro, p.hoja, z, p.col, desc));
    }
    pub(super) fn tecla_filtro(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        let p = self.filtro.as_mut()?;
        match k {
            Tecla::Esc => self.filtro = None,
            Tecla::Intro => self.aceptar_filtro(),
            Tecla::Aba => p.rodar(1.),
            Tecla::Arr => p.rodar(-1.),
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                p.campo.tecla(k, m, texto);
                p.desde = 0;
            }
        }
        None
    }
    /// Buttons of the filtered headers.
    pub(super) fn botones_filtro(&mut self) {
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let b = v.botones.clone();
        self.zonas.extend(b.into_iter().map(|(c, col)| (c, Accion::MenuFiltro(col))));
    }
    pub(super) fn pintar_filtro(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = &self.filtro else { return };
        let v = p.lista();
        let (campo, desde, faltan) = (p.campo.clone(), p.desde.min(v.len().saturating_sub(FILAS)), p.faltan);
        let estandar = Accion::Dialogo(dialogo::Act::Abrir(dialogo::Abre::Estandar(p.col.min(u16::MAX as u32 - 1) as u16)));
        let todos = !v.is_empty() && v.iter().all(|i| p.opciones[*i].visible);
        let ver: Vec<(Option<usize>, String, bool)> = std::iter::once((None, crate::idioma::tr(if campo.texto.is_empty() { "(Todos)" } else { "(Todo lo encontrado)" }).to_string(), todos))
            .chain(v.iter().skip(desde).take(FILAS).map(|i| {
                let x = &p.opciones[*i];
                (Some(*i), if x.texto.is_empty() { crate::idioma::tr("(Vacías)").into() } else { x.texto.replace('\n', " ") }, x.visible)
            }))
            .collect();
        let alto = 8. + 3. * 26. + 8. + 34. + (FILAS + 1) as f32 * 22. + if faltan { 22. } else { 0. } + 40.;
        let (x, mut y) = (p.sitio.0.min(aw - ANCHO - 4.).max(2.), p.sitio.1.min(ah - alto - 4.).max(2.));
        self.zonas.push(([0., 0., aw, ah], Accion::FiltroCerrar));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ANCHO, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ANCHO, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ANCHO, alto, 1., t.linea));
        self.zonas.push(([x, y, ANCHO, alto], Accion::Campo(Cual::Filtro)));
        y += 4.;
        for (s, d) in [("Ordenar de menor a mayor", false), ("Ordenar de mayor a menor", true)] {
            self.boton(o, s, x + 4., y, 26., Accion::FiltroOrdenar(d), t);
            y += 26.;
        }
        self.boton(o, "Filtro estándar…", x + 4., y, 26., estandar, t);
        y += 26.;
        o.push(Orden::Rect { x: x + 8., y: y + 3., w: ANCHO - 16., h: 1. / self.e, color: t.linea });
        y += 8.;
        let c = [x + 8., y, ANCHO - 16., 26.];
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.acento));
        if campo.texto.is_empty() {
            self.rotulo(o, "Buscar", c[0] + 8., c[1] + 13., TAM, t.tenue, false);
        }
        let cara = self.fuentes.buscar("Carlito", false, false);
        let e = self.pintar_campo(o, &campo, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &cara, TAM, t.texto, t);
        self.escritos.push((Cual::Filtro, e));
        self.zonas.push((c, Accion::Campo(Cual::Filtro)));
        y += 32.;
        for (i, s, si) in ver {
            let c = [x + 4., y, ANCHO - 16., 22.];
            if dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            let q = [x + 10., y + 4., 14., 14.];
            self.pintar_marca(o, q, si, t);
            self.recortado_crudo(o, &s, x + 32., y + 11., ANCHO - 48., TAM, t.texto);
            self.zonas.push((c, Accion::FiltroMarca(i)));
            y += 22.;
        }
        if v.len() > FILAS {
            let (y0, h) = (y - FILAS as f32 * 22., FILAS as f32 * 22.);
            let g = (h * FILAS as f32 / v.len() as f32).max(14.);
            let k = desde as f32 / (v.len() - FILAS) as f32;
            o.push(Orden::Rect { x: x + ANCHO - 8., y: y0 + (h - g) * k, w: 4., h: g, color: t.tenue });
        }
        y = p_fin(y, FILAS + 1, v.len() + 1);
        if faltan {
            self.rotulo(o, "Solo se enseñan los 10.000 primeros", x + 10., y + 11., 13., t.tenue, false);
            y += 22.;
        }
        let w = self.boton(o, "Aceptar", x + 8., y + 5., 28., Accion::FiltroAceptar, t);
        self.boton(o, "Cancelar", x + 14. + w, y + 5., 28., Accion::FiltroCerrar, t);
    }
}
/// The panel keeps the same size even if the list is short.
fn p_fin(y: f32, filas: usize, hay: usize) -> f32 {
    y + filas.saturating_sub(hay) as f32 * 22.
}
