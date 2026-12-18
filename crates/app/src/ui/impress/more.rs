//! More of the slide editor: zoom, the animation, layout and view menus, groups, rotation,
//! table rows and columns, find and replace, and exporting a slide or page as PNG or SVG.
use super::*;
use presentacion::animacion::{Animo, EFECTOS};
use presentacion::edicion::{Hallazgo, Tabla};
use presentacion::{CeldaVista, TextoVista};

/// What the editing area shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::interfaz) enum Modo {
    #[default]
    Normal,
    /// Every slide as a grid of thumbnails, to reorder them.
    Clasificador,
    /// The masters and their layouts, edited like slides.
    Patron,
    /// Titles and main text of every slide as editable lines.
    Outline,
    /// The slide and its notes on a page.
    NotesPage,
}

/// State of the features in this module, kept together so the view stays small.
#[derive(Default)]
pub(in crate::interfaz) struct Extra {
    /// Zoom over "fit to window"; `None` is fit.
    pub zoom: Option<f32>,
    /// Scroll of a zoomed slide, in screen points.
    pub desp: (f32, f32),
    /// Scale that fits the slide in its area, from the last placing.
    pub ajuste: f32,
    pub modo: Modo,
    pub hallazgos: Vec<Hallazgo>,
    pub cual: usize,
    /// Cell a table menu acts on when not writing in one.
    pub celda_menu: Option<(usize, usize)>,
    /// Effects of the slide in view, by its version.
    pub efectos: Option<(usize, u64, Vec<(u32, usize, bool)>)>,
    pub rejilla: super::clasificador::Rejilla,
    /// The slide to go back to when the master view closes.
    pub volver: usize,
    /// Scroll of the master view's panel.
    pub desp_patron: f32,
    /// The next picture chosen is the background, not a new shape.
    pub imagen_fondo: bool,
    /// The next PNG export writes every slide.
    pub png_todas: bool,
    pub outline: super::outline::OutlineView,
    pub media: super::media_view::MediaCache,
}

/// Largest zoom, over fit to window.
const ZOOM_MAX: f32 = 4.;
/// Width of an exported slide, in pixels.
pub(super) const ANCHO_PNG: usize = 1920;

impl VistaLaminas {
    pub(in crate::interfaz) fn zoom(&self) -> f32 {
        self.extra.zoom.unwrap_or(1.)
    }
    pub(in crate::interfaz) fn poner_zoom(&mut self, z: f32) {
        let z = z.clamp(0.25, ZOOM_MAX);
        self.extra.zoom = ((z - 1.).abs() > 0.001).then_some(z);
        if self.extra.zoom.is_none() {
            self.extra.desp = (0., 0.);
        }
    }
    /// Zoom that keeps the point under the mouse (if it is over the slide) where it is.
    pub(in crate::interfaz) fn poner_zoom_en(&mut self, z: f32, raton: (f32, f32)) {
        let kfit = self.extra.ajuste;
        if kfit <= 0. {
            return self.poner_zoom(z);
        }
        // Several steps may come before the next paint: place the slide as it is now.
        self.colocar(kfit);
        let s = self.sitio;
        self.poner_zoom(z);
        let l = s.lienzo;
        if self.extra.zoom.is_some() && dentro(l, raton.0, raton.1) {
            let p = ((raton.0 - s.ox) / s.k.max(0.01), (raton.1 - s.oy) / s.k.max(0.01));
            let k = kfit * self.zoom();
            // `colocar` puts the slide at margin minus scroll: the scroll that leaves `p` there.
            self.extra.desp = (l[0] + 20. - (raton.0 - p.0 * k), l[1] + 18. - (raton.1 - p.1 * k));
        }
        self.colocar(kfit);
    }
    /// Scrolls a slide bigger than its area. Returns false if it fits.
    pub(in crate::interfaz) fn rodar_zoom(&mut self, dx: f32, dy: f32) -> bool {
        let (sw, sh) = self.medidas();
        let s = self.sitio;
        let (w, h) = (sw * s.k + 40., sh * s.k + 36.);
        if w <= s.lienzo[2] + 0.5 && h <= s.lienzo[3] + 0.5 {
            return false;
        }
        let d = &mut self.extra.desp;
        d.0 = (d.0 + dx).clamp(0., (w - s.lienzo[2]).max(0.));
        d.1 = (d.1 + dy).clamp(0., (h - s.lienzo[3]).max(0.));
        true
    }
    /// Places the slide in its area, zoomed and scrolled. `k` is the fitting scale.
    pub(super) fn colocar(&mut self, k: f32) {
        let (sw, sh) = self.medidas();
        let z = self.zoom();
        self.extra.ajuste = k;
        let s = &mut self.sitio;
        s.k = (k * z).max(0.01);
        let l = s.lienzo;
        let (w, h) = (sw * s.k, sh * s.k);
        let d = &mut self.extra.desp;
        let eje = |x0: f32, ancho: f32, lado: f32, margen: f32, d: &mut f32| {
            if lado + margen <= ancho {
                *d = 0.;
                (x0 + (ancho - lado) / 2.).round()
            } else {
                *d = d.clamp(0., lado + margen - ancho);
                (x0 + margen / 2. - *d).round()
            }
        };
        s.ox = eje(l[0], l[2], w, 40., &mut d.0);
        s.oy = eje(l[1], l[3], h, 36., &mut d.1);
    }
    /// Text view of a body: the shape's own or one of its table cells.
    pub(in crate::interfaz) fn tv_de(&self, forma: u32, cuerpo: u32) -> Option<&TextoVista> {
        let f = self.forma(forma)?;
        match &f.texto {
            Some(t) if t.cuerpo == cuerpo || f.celdas.is_empty() => Some(t),
            _ => f.celdas.iter().find(|c| c.texto.cuerpo == cuerpo).map(|c| &c.texto).or(f.texto.as_ref()),
        }
    }
    /// Text view of what is being written in.
    pub(in crate::interfaz) fn tv_actual(&self) -> Option<&TextoVista> {
        let t = self.texto.as_ref()?;
        self.tv_de(t.forma, t.cuerpo)
    }
    /// Table cell under a point of the slide.
    pub(in crate::interfaz) fn celda_en(&self, id: u32, sx: f32, sy: f32) -> Option<&CeldaVista> {
        let f = self.forma(id)?;
        let lejos = |c: &&CeldaVista| {
            let [x, y, w, h] = c.caja;
            (x - sx).max(sx - x - w).max(0.) + (y - sy).max(sy - y - h).max(0.)
        };
        f.celdas.iter().min_by(|a, b| lejos(a).total_cmp(&lejos(b)))
    }
    /// Cell being written in, as row and column.
    pub(in crate::interfaz) fn celda_actual(&self) -> Option<(usize, usize)> {
        let t = self.texto.as_ref()?;
        self.forma(t.forma)?.celdas.iter().find(|c| c.texto.cuerpo == t.cuerpo).map(|c| (c.fila, c.col))
    }
    /// Starts writing in a table cell.
    pub(in crate::interfaz) fn escribir_celda(&mut self, id: u32, cuerpo: u32, pos: PosT) {
        self.sel = vec![id];
        self.texto = Some(EnTexto { forma: id, cuerpo, cur: pos, ancla: pos, pendiente: vec![], x: None });
    }
    /// Effects of each shape on the slide in view: id, click and whether it is an exit.
    pub(in crate::interfaz) fn efectos_vistos(&mut self) -> &[(u32, usize, bool)] {
        let (i, ver) = (self.actual, self.ver(self.actual));
        if self.extra.efectos.as_ref().is_none_or(|x| x.0 != i || x.1 != ver) {
            let v = match &mut self.editor {
                Some(e) => e.efectos(i).into_iter().enumerate().flat_map(|(k, p)| p.into_iter().map(move |a: Animo| (a.id, k, a.salida))).collect(),
                None => vec![],
            };
            self.extra.efectos = Some((i, ver, v));
        }
        self.extra.efectos.as_ref().map_or(&[], |x| &x.2)
    }
}

impl App {
    /// Orders of this module; true if it was one of them.
    pub(super) fn op_mas(&mut self, o: Op) -> bool {
        match o {
            Op::MenuAnimacion => self.menu_animacion(),
            Op::Efecto(k, salida) => {
                let ids = self.afectadas();
                if ids.is_empty() {
                    self.anotar("Elige una forma para animarla");
                    return true;
                }
                let e = (k != QUITAR).then(|| (EFECTOS[k as usize % EFECTOS.len()].1, salida));
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_efecto(v.actual, &ids, e));
            }
            Op::Agrupar => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let cajas: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.forma(*id).map(|f| (*id, f.caja))).collect();
                    let g = v.editor.as_mut().ok_or("no se puede editar")?.agrupar_formas(v.actual, &cajas)?;
                    v.sel = vec![g];
                    Ok(())
                });
            }
            Op::Desagrupar => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    if v.sel.is_empty() {
                        return Err("elige un grupo".into());
                    }
                    let (i, grupos) = (v.actual, v.sel.clone());
                    let mut sueltas = vec![];
                    // Every selected group, as one step to undo.
                    v.editor.as_mut().ok_or("no se puede editar")?.agrupar(|e| {
                        for id in &grupos {
                            sueltas.extend(e.desagrupar(i, *id)?);
                        }
                        Ok(())
                    })?;
                    v.sel = sueltas;
                    Ok(())
                });
            }
            Op::Girar(d) => {
                let ids = self.afectadas();
                self.en_laminas(|v, _| {
                    let g: Vec<(u32, [f32; 4], f32)> = ids.iter().filter_map(|id| v.forma(*id)).map(|f| (f.id, f.caja, f.giro + d as f32)).collect();
                    v.editor.as_mut().ok_or("no se puede editar")?.girar_formas(v.actual, &g)
                });
            }
            Op::MenuDiseno => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return true;
                }
                let Some(v) = self.laminas() else { return true };
                let i = v.actual;
                let Some(e) = v.editor.as_mut() else { return true };
                let actual = e.diseno_de(i);
                let mut o2: Vec<barra::Opcion> = e.disenos().into_iter().take(40).enumerate().map(|(k, n)| op(format!("{}{n}", if actual == Some(k) { "✓ " } else { "     " }), "", Accion::Proyector(Op::Diseno(k as u8)))).collect();
                o2.extend([
                    raya(),
                    op("Fondo…", "", Accion::Proyector(Op::Patron(super::OpP::MenuFondo))),
                    op("Colores y fuentes…", "", Accion::Proyector(Op::Patron(super::OpP::MenuTema))),
                    op("Editar el patrón", "", Accion::Proyector(Op::Modo(2))),
                ]);
                self.menu_op(o, o2);
            }
            Op::Diseno(k) => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    v.sel.clear();
                    v.editor.as_mut().ok_or("no se puede editar")?.cambiar_diseno(v.actual, k as usize)
                });
            }
            Op::MenuVer => {
                let modo = self.laminas().map(|v| v.extra.modo).unwrap_or_default();
                let marca = |m: Modo, s: &str| format!("{}{s}", if m == modo { "✓ " } else { "     " });
                let v = vec![
                    op(marca(Modo::Normal, "Normal"), "", Accion::Proyector(Op::Modo(0))),
                    op(marca(Modo::Clasificador, "Clasificador de diapositivas"), "", Accion::Proyector(Op::Modo(1))),
                    op(marca(Modo::Patron, "Patrón de diapositivas"), "", Accion::Proyector(Op::Modo(2))),
                    op(marca(Modo::Outline, "Esquema"), "", Accion::Proyector(Op::Modo(3))),
                    op(marca(Modo::NotesPage, "Página de notas"), "", Accion::Proyector(Op::Modo(4))),
                    raya(),
                    op("Acercar", "Ctrl++", Accion::Zoom(1)),
                    op("Alejar", "Ctrl+−", Accion::Zoom(-1)),
                    op("Ajustar a la ventana", "Ctrl+0", Accion::Zoom(0)),
                ];
                self.menu_op(o, v);
            }
            Op::Modo(m) => {
                let modo = [Modo::Normal, Modo::Clasificador, Modo::Patron, Modo::Outline, Modo::NotesPage][m as usize % 5];
                if matches!(modo, Modo::Patron | Modo::Outline) {
                    if let Err(e) = self.preparar_laminas() {
                        self.anotar(e);
                        return true;
                    }
                }
                let Some(v) = self.laminas() else { return true };
                if let Err(e) = v.dejar_notas() {
                    self.anotar(e);
                    return true;
                }
                let Some(v) = self.laminas() else { return true };
                v.salir_patron();
                v.dejar_texto();
                v.sel.clear();
                v.gesto = Gesto::Nada;
                if modo == Modo::Patron {
                    if let Err(e) = v.entrar_patron() {
                        self.anotar(e);
                    }
                } else {
                    v.extra.modo = modo;
                }
            }
            Op::Tabla(k) => self.tabla_laminas(k),
            _ => return false,
        }
        true
    }
    fn menu_animacion(&mut self) {
        let ids = self.afectadas();
        let actual: Vec<(u32, usize, bool)> = self.laminas().map(|v| v.efectos_vistos().to_vec()).unwrap_or_default();
        let tiene = |s: bool| ids.first().and_then(|id| actual.iter().find(|a| a.0 == *id && a.2 == s)).is_some();
        let panel = op("Panel de animación…", "", Accion::Proyector(Op::Extra(super::OpX::AnimationPane)));
        if ids.is_empty() {
            // Without a shape chosen there is only the list of the slide's effects.
            self.menu_op(Op::MenuAnimacion, vec![panel]);
            return;
        }
        let mut v: Vec<barra::Opcion> = vec![];
        for salida in [false, true] {
            let pre = if salida { "Salida" } else { "Entrada" };
            v.extend(EFECTOS.iter().enumerate().map(|(k, (n, _))| op(format!("{}: {}", crate::idioma::tr(pre), crate::idioma::tr(n)), "", Accion::Proyector(Op::Efecto(k as u8, salida)))));
            v.push(raya());
        }
        v.extend(super::patron::opciones_enfasis(!actual.iter().any(|a| ids.contains(&a.0))));
        if tiene(false) || tiene(true) || actual.iter().any(|a| ids.contains(&a.0)) {
            v.push(op("Quitar animación", "", Accion::Proyector(Op::Efecto(QUITAR, false))));
        } else {
            v.pop();
        }
        v.extend([raya(), panel]);
        self.menu_op(Op::MenuAnimacion, v);
    }
    /// Adds or removes a row or column of the table being edited.
    fn tabla_laminas(&mut self, k: u8) {
        let Some(v) = self.laminas() else { return };
        let celda = v.celda_actual().or(v.extra.celda_menu);
        let id = v.texto.as_ref().map(|t| t.forma).or(v.sel.first().copied());
        let (Some((f, c)), Some(id)) = (celda, id) else {
            self.anotar("Pulsa antes en una celda de la tabla");
            return;
        };
        let (filas, n, accion) = match k {
            0 => (true, f, Tabla::Antes),
            1 => (true, f, Tabla::Detras),
            2 => (true, f, Tabla::Quitar),
            3 => (false, c, Tabla::Antes),
            4 => (false, c, Tabla::Detras),
            _ => (false, c, Tabla::Quitar),
        };
        self.en_laminas(|v, _| {
            v.dejar_texto();
            v.sel = vec![id];
            v.editor.as_mut().ok_or("no se puede editar")?.tabla(v.actual, id, filas, n, accion)
        });
    }
    /// Options for a table, in its right-click menu.
    pub(super) fn opciones_tabla(&self) -> Vec<barra::Opcion> {
        let t = |k: u8| Accion::Proyector(Op::Tabla(k));
        vec![op("Insertar fila encima", "", t(0)), op("Insertar fila debajo", "", t(1)), op("Insertar columna a la izquierda", "", t(3)), op("Insertar columna a la derecha", "", t(4)), op("Eliminar fila", "", t(2)), op("Eliminar columna", "", t(5))]
    }
    /// Tab in a table cell: the next one, or a new row after the last.
    pub(super) fn tab_en_tabla(&mut self, atras: bool) -> bool {
        let Some(v) = self.laminas() else { return false };
        let Some(t) = v.texto.clone() else { return false };
        let Some(f) = v.forma(t.forma) else { return false };
        if f.celdas.is_empty() {
            return false;
        }
        let k = f.celdas.iter().position(|c| c.texto.cuerpo == t.cuerpo).unwrap_or(0);
        let n = f.celdas.len();
        if !atras && k + 1 == n {
            let fila = f.celdas[k].fila;
            self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.tabla(v.actual, t.forma, true, fila, Tabla::Detras));
            let fuentes = &mut self.fuentes;
            let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return true };
            v.asegurar(fuentes);
            if let Some(c) = v.forma(t.forma).and_then(|f| f.celdas.get(k + 1)).map(|c| c.texto.cuerpo) {
                v.escribir_celda(t.forma, c, PosT::default());
            }
            return true;
        }
        let j = if atras { (k + n - 1) % n } else { k + 1 };
        let c = f.celdas[j].texto.cuerpo;
        let fin = v.editor.as_mut().map(|e| e.fin_texto(v.actual, c)).unwrap_or_default();
        v.escribir_celda(t.forma, c, fin);
        if let Some(x) = &mut v.texto {
            x.ancla = PosT::default();
        }
        true
    }

    // ---------- Find and replace ----------

    pub(in crate::interfaz) fn buscar_laminas(&mut self, s: &str) {
        let Some(v) = self.laminas() else { return };
        v.extra.hallazgos.clear();
        v.extra.cual = 0;
        if s.is_empty() {
            return;
        }
        if self.preparar_laminas().is_err() {
            return;
        }
        let patron = self.patron_de(s);
        let Some(v) = self.laminas() else { return };
        let Some(e) = v.editor.as_mut() else { return };
        v.extra.hallazgos = patron.map(|p| e.buscar_patron(&p)).unwrap_or_default();
        // The first one from the slide in view on.
        let i = v.actual;
        v.extra.cual = v.extra.hallazgos.iter().position(|h| h.diapo >= i).unwrap_or(0);
        self.ver_hallazgo();
    }
    /// After a change: the results again, without moving.
    pub(in crate::interfaz) fn rebuscar_laminas(&mut self, s: &str) {
        let patron = self.patron_de(s);
        let Some(v) = self.laminas() else { return };
        let Some(e) = v.editor.as_mut() else { return };
        v.extra.hallazgos = patron.map(|p| e.buscar_patron(&p)).unwrap_or_default();
        v.extra.cual = v.extra.cual.min(v.extra.hallazgos.len().saturating_sub(1));
    }
    pub(in crate::interfaz) fn siguiente_laminas(&mut self, d: i32) {
        // The text may have changed since the search.
        let s = self.busca.as_ref().map(|b| b.texto.clone()).unwrap_or_default();
        self.rebuscar_laminas(&s);
        let Some(v) = self.laminas() else { return };
        let n = v.extra.hallazgos.len();
        if n == 0 {
            return;
        }
        v.extra.cual = (v.extra.cual as i64 + d as i64).rem_euclid(n as i64) as usize;
        self.ver_hallazgo();
    }
    /// Goes to the slide of the current result and selects it.
    fn ver_hallazgo(&mut self) {
        let fuentes = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return };
        let Some(h) = v.extra.hallazgos.get(v.extra.cual).cloned() else { return };
        if v.extra.modo != Modo::Normal {
            v.extra.modo = Modo::Normal;
        }
        if let Err(e) = v.ir(h.diapo) {
            self.anotar(e);
            return;
        }
        v.asegurar(fuentes);
        v.escribir_celda(h.forma, h.cuerpo, h.hasta);
        if let Some(t) = &mut v.texto {
            t.ancla = h.desde;
        }
    }
    pub(in crate::interfaz) fn reemplazar_laminas(&mut self, por: &str, todo: bool) {
        let s = self.busca.as_ref().map(|b| b.texto.clone()).unwrap_or_default();
        self.rebuscar_laminas(&s);
        let Some(v) = self.laminas() else { return };
        let h: Vec<Hallazgo> = if todo { v.extra.hallazgos.clone() } else { v.extra.hallazgos.get(v.extra.cual).cloned().into_iter().collect() };
        if h.is_empty() {
            return;
        }
        let Some(patron) = self.patron_de(&s) else { return };
        let Some(n) = self.en_laminas(|v, _| {
            v.dejar_texto();
            v.editor.as_mut().ok_or("no se puede editar")?.reemplazar_patron(&h, &patron, por)
        }) else {
            return;
        };
        let s = self.busca.as_ref().map(|b| b.texto.clone()).unwrap_or_default();
        self.rebuscar_laminas(&s);
        if todo {
            self.anotar(if n == 1 { "1 cambio".into() } else { format!("{n} cambios") });
        } else {
            self.ver_hallazgo();
        }
    }

    // ---------- PNG and SVG ----------

    /// The save dialog for the slide or page in view as an image.
    pub(super) fn pedir_imagen(&mut self, svg: bool) -> Option<Orden2> {
        let p = self.pestanas.get(self.actual)?;
        let Vista::Laminas(v) = &p.vista else { return None };
        let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0);
        let carpeta = p.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        Some(Orden2::GuardarComo { id: p.id, nombre: format!("{base}-{}.{}", v.actual + 1, if svg { "svg" } else { "png" }), carpeta, pdf: false })
    }
    /// Draws the slide or page in view and writes it as PNG, or as SVG if the name says so.
    /// A copy: the document stays as it was.
    pub(in crate::interfaz) fn exportar_imagen(&mut self, ruta: PathBuf) -> Option<Orden2> {
        if self.exportar_todas(&ruta) {
            return None;
        }
        let svg = ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let fuentes = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return None };
        let (i, dibujo) = (v.actual, v.es_dibujo());
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (sw, sh) = v.medidas();
        let Some(p) = v.pagina(i, fuentes) else { return None };
        let r = if svg {
            ooxml::guardar_atomico(&ruta, super::svg::de_pagina(&p).as_bytes()).map_err(|e| e.to_string())
        } else {
            let h = ((ANCHO_PNG as f32 * sh / sw.max(1.)).round() as usize).clamp(1, 8000);
            guardar_png(&Mapa::de(&p, ANCHO_PNG, h, 0xFFFFFF, &mut self.pintor), &ruta)
        };
        match r {
            Ok(()) => self.anotar(if dibujo { trf!("Exportada la página {} a {}", i + 1, nombre) } else { trf!("Exportada la diapositiva {} a {}", i + 1, nombre) }),
            Err(e) => self.anotar(trf!("No se ha exportado: {}", e)),
        }
        None
    }
}

/// Effect index that removes the animation.
pub(super) const QUITAR: u8 = 255;

pub(super) fn guardar_png(m: &Mapa, ruta: &Path) -> Result<(), String> {
    let b: Vec<u8> = m.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut tmp = ruta.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    image::save_buffer_with_format(&tmp, &b, m.w as u32, m.h as u32, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, ruta).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}
