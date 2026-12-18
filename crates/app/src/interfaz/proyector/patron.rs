//! Master view: the masters and their layouts in the side panel, edited on the canvas like
//! slides (the editor treats them as pseudo-slides from `PATRON` on). Also the slide background
//! and the built-in designs (theme colours and fonts).
use super::mas::Modo;
use super::*;
use presentacion::animacion::{Inicio, ENFASIS};
use presentacion::edicion::{ClasePatron, Fondo, PATRON, TEMAS};

/// Orders of the master view, the background and the designs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::interfaz) enum OpP {
    MenuFondo,
    /// Own background colour; `None` takes the layout's or master's.
    Fondo(Option<u32>),
    FondoImagen,
    /// The background of the slide in view, for every slide (through the master).
    FondoTodas,
    MenuTema,
    Tema(u8),
    /// The last `n` menus of the toolbar, which did not fit.
    Mas(u8),
    /// Header and footer dialog.
    Pie,
    /// The slide goes on by itself after so many seconds (0: only on click).
    Avance(u8),
    /// The timing of the slide in view, for all.
    AvanceTodas,
    /// Every slide as a PNG file: asks for the first name.
    PngTodas,
    /// Emphasis or motion path from `ENFASIS`.
    Enfasis(u8),
    /// When the chosen shape's last effect starts: on click, with or after the previous one.
    Inicio(u8),
}
/// The menus at the end of the toolbar, in order, which go into "»" when the window is narrow.
pub(super) const MENUS_FIN: [(&str, Op); 6] = [("Organizar", Op::MenuOrden), ("Diseño", Op::MenuDiseno), ("Animación", Op::MenuAnimacion), ("Transición", Op::MenuTransicion), ("Presentación", Op::Extra(super::OpX::MenuShow)), ("Ver", Op::MenuVer)];
pub(super) fn ayuda(o: OpP) -> &'static str {
    match o {
        OpP::MenuFondo => "Fondo de la diapositiva",
        OpP::MenuTema => "Colores y fuentes de toda la presentación",
        OpP::Mas(_) => "Más menús",
        _ => "",
    }
}
/// Emphasis, motion paths and, if the shape is animated, when its last effect starts.
pub(super) fn opciones_enfasis(sin_efectos: bool) -> Vec<barra::Opcion> {
    let nombre = |n: &str, e: &presentacion::animacion::Efecto| match e {
        presentacion::animacion::Efecto::Trayecto(..) => crate::idioma::tr(n).to_string(),
        _ => format!("{}: {}", crate::idioma::tr("Énfasis"), crate::idioma::tr(n)),
    };
    let mut v: Vec<barra::Opcion> = ENFASIS.iter().enumerate().map(|(k, (n, e))| op(nombre(n, e), "", Accion::Proyector(Op::Patron(OpP::Enfasis(k as u8))))).collect();
    v.push(raya());
    if !sin_efectos {
        v.extend([("Empezar al hacer clic", 0), ("Empezar con la anterior", 1), ("Empezar después de la anterior", 2)].map(|(s, k)| op(s, "", Accion::Proyector(Op::Patron(OpP::Inicio(k))))));
        v.push(raya());
    }
    v
}
/// Seconds offered for slides that go on by themselves.
const AVANCES: [u8; 6] = [2, 5, 10, 15, 30, 60];
/// Background colours offered.
const FONDOS: [(&str, u32); 10] = [
    ("Blanco", 0xFFFFFF),
    ("Gris claro", 0xF2F2F2),
    ("Crema", 0xFBF6E9),
    ("Azul claro", 0xDDEBF7),
    ("Verde claro", 0xE2F0D9),
    ("Gris oscuro", 0x404040),
    ("Azul oscuro", 0x1F3864),
    ("Verde oscuro", 0x1E4D2B),
    ("Granate", 0x5C1A1A),
    ("Negro", 0x000000),
];
/// Height of the master view bar, where the notes go in the normal view.
pub(super) const ALTO_BARRA_PATRON: f32 = 40.;

/// A row of the master panel: pseudo-slide and the box of its thumbnail.
struct Fila {
    i: usize,
    caja: [f32; 4],
    diseno: bool,
}

impl VistaLaminas {
    pub(in crate::interfaz) fn en_patron(&self) -> bool {
        self.extra.modo == Modo::Patron
    }
    /// Keeps the current slide within the presentation; a master or layout stays as it is.
    pub(in crate::interfaz) fn acotar(&mut self) {
        if self.actual < PATRON {
            self.actual = self.actual.min(self.num().saturating_sub(1));
        }
    }
    /// Shows the master of the slide in view (its layout), to edit it.
    pub(super) fn entrar_patron(&mut self) -> Result<(), String> {
        if self.en_patron() {
            return Ok(());
        }
        self.dejar_notas()?;
        self.dejar_texto();
        let i = self.actual.min(self.num().saturating_sub(1));
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        let k = e.patron_de(i).ok_or("la presentación no tiene patrón")?;
        (self.extra.volver, self.actual, self.extra.modo) = (i, k, Modo::Patron);
        self.sel.clear();
        self.gesto = Gesto::Nada;
        Ok(())
    }
    /// Back to the slides, on the one that was in view.
    pub(in crate::interfaz) fn salir_patron(&mut self) {
        if !self.en_patron() {
            return;
        }
        self.dejar_texto();
        self.sel.clear();
        self.gesto = Gesto::Nada;
        self.extra.modo = Modo::Normal;
        self.actual = self.extra.volver.min(self.num().saturating_sub(1));
    }
    /// Status bar text in the master view.
    pub(in crate::interfaz) fn estado_patron(&self) -> Option<String> {
        let k = self.actual.checked_sub(PATRON)?;
        let x = self.editor.as_ref()?.patrones().get(k)?;
        Some(match x.clase {
            ClasePatron::Patron => trf!("Patrón: {}", x.nombre),
            _ => trf!("Diseño: {}", x.nombre),
        })
    }
    /// Masters and layouts in the panel, with where each thumbnail goes.
    fn filas_patron(&self) -> Vec<Fila> {
        let Some(e) = &self.editor else { return vec![] };
        let s = self.sitio;
        let [x, y, w, _] = s.panel;
        let (mw, mh) = s.mini;
        let mut v = vec![];
        let mut ty = y + 10. - self.extra.desp_patron;
        for (k, p) in e.patrones().iter().enumerate() {
            let diseno = match p.clase {
                ClasePatron::Patron => false,
                ClasePatron::Diseno => true,
                ClasePatron::Tema => continue,
            };
            // Layouts hang from their master, smaller.
            let (tx, tw) = if diseno { (x + 34., (mw - 16.).min(w - 44.)) } else { (x + 18., mw + 10.) };
            let th = tw * mh / mw.max(1.);
            v.push(Fila { i: PATRON + k, caja: [tx, ty, tw, th], diseno });
            ty += th + 30.;
        }
        v
    }
    /// The panel of the master view: each master and its layouts with their names.
    pub(super) fn pintar_panel_patron(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, e: f32, t: &Tema) {
        let s = self.sitio;
        let [x, y, w, h] = s.panel;
        l.rect(x * e, y * e, w * e, h * e, t.barra);
        l.rect((x + w) * e - 1., y * e, 1., h * e, t.linea);
        let filas = self.filas_patron();
        // Scrolled no further than the last row.
        let fondo = filas.last().map_or(0., |r| r.caja[1] + r.caja[3] + 30. + self.extra.desp_patron - y);
        self.extra.desp_patron = self.extra.desp_patron.min((fondo - h).max(0.)).max(0.);
        l.meter_recorte(x * e, y * e, w * e, h * e);
        let cara = f.buscar("Carlito", false, false);
        let mut o = vec![];
        let nombres: Vec<String> = self.editor.as_ref().map(|ed| ed.patrones().iter().map(|p| p.nombre.clone()).collect()).unwrap_or_default();
        for r in self.filas_patron() {
            let [tx, ty, tw, th] = r.caja;
            if ty > y + h || ty + th + 24. < y {
                continue;
            }
            let ver = self.ver(r.i);
            let (wp, hp) = ((tw * e).round() as usize, (th * e).round() as usize);
            let clave = ver ^ ((wp as u64) << 56);
            if !self.minis.contains_key(&clave) {
                if let Some(p) = self.pagina_patron(r.i, f) {
                    self.minis.insert(clave, Mapa::de(&p, wp, hp, 0xFFFFFF, pintor));
                }
            }
            let elegido = r.i == self.actual;
            if elegido {
                l.rect((tx - 3.) * e, (ty - 3.) * e, (tw + 6.) * e, (th + 6.) * e, t.acento);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (tw + 2.) * e, (th + 2.) * e, t.linea);
            }
            if let Some(m) = self.minis.get(&clave) {
                l.volcar((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            if r.diseno {
                o.push(Orden::Linea { x0: x + 24., y0: ty - 22., x1: x + 24., y1: ty + th / 2., grosor: 1., color: t.linea, patron: dibujo::Patron::Continuo });
                o.push(Orden::Linea { x0: x + 24., y0: ty + th / 2., x1: tx - 4., y1: ty + th / 2., grosor: 1., color: t.linea, patron: dibujo::Patron::Continuo });
            }
            let n = nombres.get(r.i - PATRON).cloned().unwrap_or_default();
            let forma = f.formar(&cara, &n);
            o.push(Orden::Recorte { x: tx, y: ty + th, w: tw + 10., h: 24. });
            o.push(Orden::Texto { x: tx, y: ty + th + 17., tam: 12., color: if elegido { t.acento } else { t.texto }, forma, giro: 0. });
            o.push(Orden::FinRecorte);
        }
        pintor.pintar(l, &o, e, 0., 0.);
        l.sacar_recorte();
    }
    /// A master or layout drawn, for its thumbnail.
    fn pagina_patron(&mut self, i: usize, f: &mut Fuentes) -> Option<Arc<Pagina>> {
        let ver = self.ver(i);
        if let Some(h) = self.hoja.as_ref().filter(|h| h.i == i && h.ver == ver) {
            return Some(h.pagina.clone());
        }
        if let Some(p) = self.hechas.get(&ver) {
            return Some(p.clone());
        }
        let e = self.editor.as_mut()?;
        let p = Arc::new(catch_unwind(AssertUnwindSafe(|| e.dibujar(i, f))).ok()?.ok()?.0);
        self.guardar_hecha(ver, p.clone());
        Some(p)
    }
    /// The master or layout under a point of the panel.
    fn patron_en(&self, x: f32, y: f32) -> Option<usize> {
        if !dentro(self.sitio.panel, x, y) {
            return None;
        }
        self.filas_patron().into_iter().find(|r| y >= r.caja[1] - 4. && y <= r.caja[1] + r.caja[3] + 26.).map(|r| r.i)
    }
    fn ir_patron(&mut self, i: usize) {
        if i != self.actual {
            self.dejar_texto();
            self.sel.clear();
            self.actual = i;
        }
        // Its thumbnail in view.
        if let Some(r) = self.filas_patron().into_iter().find(|r| r.i == i) {
            let p = self.sitio.panel;
            if r.caja[1] < p[1] {
                self.extra.desp_patron -= p[1] - r.caja[1] + 8.;
            } else if r.caja[1] + r.caja[3] + 26. > p[1] + p[3] {
                self.extra.desp_patron += r.caja[1] + r.caja[3] + 26. - p[1] - p[3];
            }
        }
    }
    /// The master or layout before or after the one in view.
    fn otro_patron(&mut self, d: i32) {
        let v: Vec<usize> = self.filas_patron().iter().map(|r| r.i).collect();
        let k = v.iter().position(|i| *i == self.actual).unwrap_or(0) as i64 + d as i64;
        if let Some(i) = v.get(k.clamp(0, v.len() as i64 - 1) as usize).copied() {
            self.ir_patron(i);
        }
    }
}

impl App {
    /// Writes every slide as `name-1.png`, `name-2.png`… next to the name chosen. True if it
    /// was asked for (instead of only the slide in view).
    pub(super) fn exportar_todas(&mut self, ruta: &Path) -> bool {
        let Some(v) = self.laminas() else { return false };
        if !std::mem::take(&mut v.extra.png_todas) {
            return false;
        }
        let base = ruta.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // The name proposed ends in the slide number: that goes.
        let base = base.rsplit_once('-').filter(|x| x.1.parse::<usize>().is_ok()).map_or(base.clone(), |x| x.0.to_string());
        let dir = ruta.parent().map(Path::to_path_buf).unwrap_or_default();
        let fuentes = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return true };
        let (sw, sh) = v.medidas();
        let h = ((super::mas::ANCHO_PNG as f32 * sh / sw.max(1.)).round() as usize).clamp(1, 8000);
        let n = v.num();
        let mut hechas = 0;
        let mut fallo = None;
        for i in 0..n {
            let Some(p) = v.pagina(i, fuentes) else { continue };
            let destino = dir.join(format!("{base}-{}.png", i + 1));
            match super::mas::guardar_png(&Mapa::de(&p, super::mas::ANCHO_PNG, h, 0xFFFFFF, &mut self.pintor), &destino) {
                Ok(()) => hechas += 1,
                Err(e) => {
                    fallo = Some(e);
                    break;
                }
            }
        }
        match fallo {
            Some(e) => self.anotar(trf!("No se ha exportado: {}", e)),
            None => self.anotar(trf!("Exportadas {} diapositivas como {}-N.png", hechas, base)),
        }
        true
    }
    /// The Transition menu's timings: on click, or by itself after some seconds.
    pub(super) fn opciones_avance(&mut self) -> Vec<barra::Opcion> {
        let actual = self.laminas().and_then(|v| {
            let i = v.actual;
            v.editor.as_mut()?.avance(i)
        });
        let marca = |si: bool| if si { "✓ " } else { "     " };
        let mut v = vec![raya(), op(format!("{}{}", marca(actual.is_none()), crate::idioma::tr("Pasar al hacer clic")), "", Accion::Proyector(Op::Patron(OpP::Avance(0))))];
        for s in AVANCES {
            v.push(op(format!("{}{}", marca(actual == Some(s as u32 * 1000)), trf!("Pasar sola a los {} s", s)), "", Accion::Proyector(Op::Patron(OpP::Avance(s)))));
        }
        v.push(op("Este tiempo en todas", "", Accion::Proyector(Op::Patron(OpP::AvanceTodas))));
        v
    }
    /// Named orders of RustyImpress for `--guion` (`o:patron`, `o:fondo:1F3864`, `o:tema:2`…).
    /// `None` if the name is not one of them.
    pub fn orden_proyector(&mut self, s: &str) -> Option<Option<Orden2>> {
        let (k, arg) = s.trim().split_once(':').unwrap_or((s.trim(), ""));
        let n = arg.parse::<u8>().unwrap_or(0);
        let o = match k {
            "normal" => Op::Modo(0),
            "clasificador" => Op::Modo(1),
            "patron" => Op::Modo(2),
            "fondo" => Op::Patron(OpP::Fondo(u32::from_str_radix(arg, 16).ok())),
            "fondo-todas" => Op::Patron(OpP::FondoTodas),
            "tema" => Op::Patron(OpP::Tema(n)),
            "menu-fondo" => Op::Patron(OpP::MenuFondo),
            "menu-tema" => Op::Patron(OpP::MenuTema),
            "menu-diseno" => Op::MenuDiseno,
            "pie" => Op::Patron(OpP::Pie),
            "png-todas" => Op::Patron(OpP::PngTodas),
            _ => return self.orden_vistas(k, arg),
        };
        self.laminas()?;
        Some(self.op_proyector(o))
    }
    fn orden_vistas(&mut self, k: &str, a: &str) -> Option<Option<Orden2>> {
        self.orden_extra(k, a)
    }
    /// Orders of the master view, background and designs.
    pub(super) fn op_patron(&mut self, o: OpP) -> Option<Orden2> {
        match o {
            OpP::MenuFondo => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return None;
                }
                let actual = self.laminas().and_then(|v| {
                    let i = v.actual;
                    v.editor.as_mut()?.color_fondo(i)
                });
                let mut v: Vec<barra::Opcion> = FONDOS.iter().map(|(n, c)| op(format!("{}{}", if actual == Some(*c) { "✓ " } else { "     " }, crate::idioma::tr(n)), "", Accion::Proyector(Op::Patron(OpP::Fondo(Some(*c)))))).collect();
                v.extend([raya(), op("Imagen…", "", Accion::Proyector(Op::Patron(OpP::FondoImagen))), op("Sin fondo propio", "", Accion::Proyector(Op::Patron(OpP::Fondo(None))))]);
                if !self.laminas().is_some_and(|v| v.en_patron()) {
                    v.extend([raya(), op("Este fondo en todas las diapositivas", "", Accion::Proyector(Op::Patron(OpP::FondoTodas)))]);
                }
                self.menu_op(Op::Patron(OpP::MenuFondo), v);
            }
            OpP::Fondo(c) => {
                self.en_laminas(|v, _| {
                    let i = v.actual;
                    let f = c.map_or(Fondo::Heredado, Fondo::Color);
                    v.editor.as_mut().ok_or("no se puede editar")?.poner_fondo(i, f)
                });
            }
            OpP::FondoImagen => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return None;
                }
                let v = self.laminas()?;
                v.extra.imagen_fondo = true;
                return Some(Orden2::Imagen(self.pestanas[self.actual].id));
            }
            OpP::FondoTodas => {
                self.en_laminas(|v, _| {
                    let i = v.actual;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let c = e.color_fondo(i).ok_or("esta diapositiva no tiene un color de fondo propio")?;
                    fondo_en_todas(e, i, Fondo::Color(c))
                });
            }
            OpP::MenuTema => {
                let v = TEMAS.iter().enumerate().map(|(k, t)| op(format!("{} · {} / {}", crate::idioma::tr(t.0), t.2, t.3), "", Accion::Proyector(Op::Patron(OpP::Tema(k as u8))))).collect();
                self.menu_op(Op::Patron(OpP::MenuTema), v);
            }
            OpP::Pie => self.abrir_pie(),
            OpP::Avance(s) => {
                let ms = (s > 0).then_some(s as u32 * 1000);
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_avance(&[v.actual], ms));
            }
            OpP::AvanceTodas => {
                self.en_laminas(|v, _| {
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let ms = e.avance(v.actual);
                    let n = e.num();
                    e.poner_avance(&(0..n).collect::<Vec<_>>(), ms)
                });
            }
            OpP::PngTodas => {
                let o = self.pedir_imagen(false);
                if let Some(v) = self.laminas() {
                    v.extra.png_todas = o.is_some();
                }
                return o;
            }
            OpP::Enfasis(k) => {
                let ids = self.afectadas();
                let e = ENFASIS[k as usize % ENFASIS.len()].1;
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_efecto(v.actual, &ids, Some((e, false))));
            }
            OpP::Inicio(k) => {
                let Some(id) = self.afectadas().first().copied() else { return None };
                let inicio = [Inicio::Clic, Inicio::ConAnterior, Inicio::TrasAnterior][k as usize % 3];
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_inicio(v.actual, id, inicio));
            }
            OpP::Mas(n) => {
                let v = MENUS_FIN[MENUS_FIN.len().saturating_sub(n as usize)..].iter().map(|(s, o)| op(*s, "", Accion::Proyector(*o))).collect();
                self.menu_op(Op::Patron(o), v);
            }
            OpP::Tema(k) => {
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_tema(k as usize));
            }
        }
        None
    }
    /// A picture chosen for the background (instead of inserting it). True if it was that.
    pub(super) fn imagen_de_fondo(&mut self, ruta: &Path) -> bool {
        let Some(v) = self.laminas() else { return false };
        if !std::mem::take(&mut v.extra.imagen_fondo) {
            return false;
        }
        let leida = std::fs::metadata(ruta).map_err(|e| e.to_string()).and_then(|m| if m.len() > 50 << 20 { Err("la imagen es demasiado grande".to_string()) } else { std::fs::read(ruta).map_err(|e| e.to_string()) });
        match leida.and_then(|b| dibujo::medir_imagen(&b).map(|x| (b, x.2)).ok_or_else(|| "ese archivo no es una imagen PNG, JPEG, GIF o BMP".to_string())) {
            Ok((b, ext)) => {
                self.en_laminas(|v, _| {
                    let i = v.actual;
                    v.editor.as_mut().ok_or("no se puede editar")?.poner_fondo(i, Fondo::Imagen(b, ext.into()))
                });
            }
            Err(e) => self.anotar(trf!("No se ha puesto el fondo: {}", e)),
        }
        true
    }
    /// Normal-view orders that make no sense on a master: what to say instead, if it is one.
    pub(super) fn fuera_del_patron(&mut self, o: Op) -> bool {
        if !self.laminas().is_some_and(|v| v.en_patron()) {
            return false;
        }
        let de_diapositiva = matches!(o, Op::Patron(OpP::Pie) | Op::MenuNueva | Op::Nueva(_) | Op::Duplicar | Op::Eliminar | Op::Ocultar | Op::MenuTransicion | Op::Transicion(_) | Op::TransicionTodas | Op::Notas | Op::MenuDiseno | Op::Diseno(_) | Op::MenuAnimacion | Op::Efecto(..));
        if de_diapositiva {
            self.anotar("Esto se hace en las diapositivas: cierra antes la vista de patrón");
        }
        de_diapositiva
    }
    /// Mouse down in the master panel. None if the canvas should answer.
    pub(super) fn pulsar_patron(&mut self, x: f32, y: f32) -> Option<()> {
        let v = self.laminas()?;
        if !dentro(v.sitio.panel, x, y) {
            return None;
        }
        if let Some(i) = v.patron_en(x, y) {
            v.ir_patron(i);
        }
        Some(())
    }
    pub(super) fn rueda_patron(&mut self, dx: f64, dy: f64) {
        let (x, y) = self.raton;
        let Some(v) = self.laminas() else { return };
        if dentro(v.sitio.panel, x, y) {
            v.extra.desp_patron = (v.extra.desp_patron + dy as f32).max(0.);
        } else if dentro(v.sitio.lienzo, x, y) {
            v.rodar_zoom(dx as f32, dy as f32);
        }
    }
    /// Keys of the master view when nothing is chosen. None if the normal view should answer.
    pub(super) fn tecla_patron(&mut self, k: Tecla) -> Option<bool> {
        let v = self.laminas()?;
        if v.texto.is_some() || !v.sel.is_empty() {
            return None;
        }
        match k {
            Tecla::RePag | Tecla::Arr | Tecla::Izq => v.otro_patron(-1),
            Tecla::AvPag | Tecla::Aba | Tecla::Der => v.otro_patron(1),
            Tecla::Esc => v.salir_patron(),
            _ => return None,
        }
        Some(true)
    }
    /// The bar under the canvas in the master view, where the notes go in the normal view.
    pub(super) fn barra_patron(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(v) = self.laminas() else { return };
        let n = v.sitio.notas;
        let texto = v.estado_patron().unwrap_or_default();
        o.push(Orden::Rect { x: n[0], y: n[1], w: n[2], h: n[3], color: t.barra });
        o.push(Orden::Rect { x: n[0], y: n[1], w: n[2], h: 1., color: t.linea });
        let my = n[1] + (n[3] - 30.) / 2.;
        let mut x = n[0] + 10.;
        for (s, a) in [("Fondo…", Accion::Proyector(Op::Patron(OpP::MenuFondo))), ("Colores y fuentes…", Accion::Proyector(Op::Patron(OpP::MenuTema)))] {
            x += self.boton_dialogo(o, s, x, my, false, a, t) + 8.;
        }
        let w = self.ancho("Cerrar vista de patrón", TAM, false) + 28.;
        let xc = n[0] + n[2] - w - 10.;
        self.boton_dialogo(o, "Cerrar vista de patrón", xc, my, true, Accion::Proyector(Op::Modo(0)), t);
        self.recortado_crudo(o, &texto, x + 8., n[1] + n[3] / 2., (xc - x - 16.).max(0.), TAM, t.tenue);
    }
}

/// Puts a background on the master of slide `i` and takes away every slide's own, as one step.
fn fondo_en_todas(e: &mut Editor, i: usize, f: Fondo) -> Result<(), String> {
    let k = e.patron_de(i).ok_or("la presentación no tiene patrón")?;
    let master = e.patrones().get(k - PATRON).map(|p| PATRON + p.patron).ok_or("la presentación no tiene patrón")?;
    e.agrupar(|e| {
        e.poner_fondo(master, f.clone())?;
        // The layouts and slides with a background of their own would hide it.
        let disenos: Vec<usize> = (0..e.patrones().len()).filter(|j| e.patrones()[*j].clase == ClasePatron::Diseno && PATRON + e.patrones()[*j].patron == master).map(|j| PATRON + j).collect();
        for d in disenos {
            if e.tiene_fondo(d) {
                e.poner_fondo(d, Fondo::Heredado)?;
            }
        }
        for j in 0..e.num() {
            if e.tiene_fondo(j) {
                e.poner_fondo(j, Fondo::Heredado)?;
            }
        }
        Ok(())
    })
}
