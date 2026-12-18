//! File > New from template (a gallery of thumbnails) and File > Save as template.
use super::comun::{Dialogo, Op};
use super::*;
use crate::componente::Componente;
use crate::plantillas::{self, Boceto, Propia, Tipo, INTEGRADAS};

const TARJETA: (f32, f32) = (150., 196.);
const HUECO: f32 = 16.;

pub(super) struct Galeria {
    pub grupo: Tipo,
    /// Whether the other components' templates can be chosen too (only outside a component window).
    pestanas: bool,
    propias: Vec<Propia>,
    /// Scrolled, in pixels, and the most it can scroll.
    desde: f32,
    max: f32,
}
impl Galeria {
    pub fn desplazar(&mut self, dy: f32) {
        self.desde = (self.desde + dy).clamp(0., self.max.max(0.));
    }
    pub fn tecla(&mut self, k: Tecla) {
        match k {
            Tecla::Aba | Tecla::AvPag => self.desplazar(if k == Tecla::Aba { 60. } else { 300. }),
            Tecla::Arr | Tecla::RePag => self.desplazar(if k == Tecla::Arr { -60. } else { -300. }),
            Tecla::Izq | Tecla::Der if self.pestanas => {
                let i = Tipo::TODOS.iter().position(|t| *t == self.grupo).unwrap_or(0) as i32 + if k == Tecla::Der { 1 } else { -1 };
                self.grupo = Tipo::TODOS[i.rem_euclid(3) as usize];
                self.desde = 0.;
            }
            _ => {}
        }
    }
}

impl App {
    /// Opens the template gallery: for the window's component, or (in a window without one, like
    /// the launcher's) with a tab per component. `None` picks the obvious one.
    pub fn abrir_plantillas(&mut self, tipo: Option<Tipo>) {
        let propio = match self.suite.componente {
            Componente::Folio => Some(Tipo::Folio),
            Componente::Abaco => Some(Tipo::Abaco),
            Componente::Proyector => Some(Tipo::Proyector),
            // No drawing templates yet: every kind, each to its own window.
            Componente::Oficina | Componente::Trazo => None,
        };
        let actual = match self.vista() {
            Some(Vista::Hoja(_)) => Tipo::Abaco,
            Some(Vista::Word(v)) if v.laminas.is_some() => Tipo::Proyector,
            Some(Vista::Laminas(_)) => Tipo::Proyector,
            _ => Tipo::Folio,
        };
        let grupo = propio.or(tipo).unwrap_or(actual);
        // The user's folder is only read now, never at startup.
        let propias = plantillas::del_usuario();
        self.comun.dialogo = Some(Dialogo::Plantillas(Galeria { grupo, pestanas: propio.is_none(), propias, desde: 0., max: 0. }));
    }
    /// The gallery with every component's templates (asked for by the launcher). One of another
    /// component goes to its own window.
    pub(super) fn abrir_plantillas_todas(&mut self) {
        self.abrir_plantillas(None);
        if let Some(Dialogo::Plantillas(g)) = &mut self.comun.dialogo {
            g.pestanas = true;
        }
    }
    /// Whether a template of this kind is created in another component's window.
    fn de_otro(&self, t: Tipo) -> bool {
        let propio = match self.suite.componente {
            Componente::Folio => Tipo::Folio,
            Componente::Abaco => Tipo::Abaco,
            Componente::Proyector => Tipo::Proyector,
            Componente::Oficina => return false,
            Componente::Trazo => return true,
        };
        t != propio
    }
    pub(super) fn elegir_plantilla(&mut self, o: Op) -> Option<Orden2> {
        let Some(Dialogo::Plantillas(g)) = &mut self.comun.dialogo else { return None };
        match o {
            Op::Grupo(i) => {
                g.grupo = Tipo::TODOS[i as usize % 3];
                g.desde = 0.;
                return None;
            }
            Op::Integrada(i) => {
                let p = INTEGRADAS.get(i as usize)?;
                self.cerrar_comun();
                let b = plantillas::integrada(p.boceto, &crate::ajustes::actuales());
                if self.de_otro(p.tipo) {
                    // Handed over as a template file: the other window makes an untitled document of it.
                    let r = (|| {
                        let (b, ext) = plantillas::a_plantilla(b, p.tipo.ext())?;
                        let r = libreoffice::carpeta_nueva().map_err(|e| e.to_string())?.join(format!("{}.{ext}", p.nombre));
                        crate::ajustes::escribir_atomico(&r, &b).map_err(|e| e.to_string())?;
                        Ok::<_, String>(r)
                    })();
                    match r {
                        Ok(r) => self.abrir(r),
                        Err(e) => self.anotar(format!("No se ha creado el documento: {e}")),
                    }
                    return None;
                }
                let titulo = self.titulo_libre(p.nombre);
                let r = self.pestana_de_bytes(titulo, p.tipo.ext(), b);
                if let Err(e) = r {
                    self.anotar(format!("No se ha creado el documento: {e}"));
                }
            }
            Op::Propia(i) => {
                let r = g.propias.get(i as usize)?.ruta.clone();
                self.cerrar_comun();
                // Through `abrir`: one of another component goes to its window.
                self.abrir(r);
            }
            _ => {}
        }
        None
    }
    pub(super) fn carpeta_plantillas(&mut self) -> Option<Orden2> {
        let d = plantillas::carpeta()?;
        if let Err(e) = std::fs::create_dir_all(&d) {
            self.anotar(format!("No se puede crear {}: {e}", d.display()));
            return None;
        }
        Some(Orden2::Fuera(d.to_string_lossy().into_owned()))
    }

    // ---------- Save as template ----------

    pub(super) fn pedir_nombre_plantilla(&mut self) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        if !matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_)) || p.leyendo {
            return;
        }
        let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0);
        let mut campo = Campo::nuevo(base);
        campo.todo();
        self.comun.dialogo = Some(Dialogo::NombrePlantilla { pestana: p.id, campo });
        self.foco = Some(Cual::Comun);
    }
    pub(super) fn guardar_plantilla(&mut self) {
        let Some(Dialogo::NombrePlantilla { pestana, campo }) = self.comun.dialogo.take() else { return };
        self.foco = None;
        match self.escribir_plantilla(pestana, &campo.texto) {
            Ok(r) => self.anotar(format!("Guardado como plantilla en {}", r.display())),
            Err(e) => self.anotar(format!("No se ha guardado la plantilla: {e}")),
        }
    }
    fn escribir_plantilla(&mut self, pestana: u64, nombre: &str) -> Result<PathBuf, String> {
        let nombre: String = nombre.chars().filter(|c| !c.is_control() && !matches!(c, '/' | '\\')).take(120).collect();
        let nombre = nombre.trim().trim_start_matches('.');
        if nombre.is_empty() {
            return Err("falta el nombre".into());
        }
        let i = self.pestanas.iter().position(|p| p.id == pestana).ok_or("el documento se ha cerrado")?;
        if i != self.actual {
            self.elegir(i);
        }
        let p = &self.pestanas[i];
        let propia = p.ruta.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let (b, ext) = match &p.vista {
            Vista::Laminas(_) => {
                self.preparar_laminas()?;
                let p = &mut self.pestanas[i];
                let Vista::Laminas(v) = &mut p.vista else { unreachable!() };
                (v.bytes()?, if matches!(propia.as_str(), "pptm" | "potm") { "pptm" } else { "pptx" })
            }
            // Presentations shown read-only: the template is the file as it is.
            Vista::Word(v) if v.laminas.is_some() => {
                let ext = if matches!(propia.as_str(), "pptm" | "potm") { "pptm" } else { "pptx" };
                (std::fs::read(&p.ruta).map_err(|e| e.to_string())?, ext)
            }
            Vista::Word(_) => {
                self.preparar_word()?;
                (self.pestanas[i].bytes()?, if matches!(propia.as_str(), "docm" | "dotm") { "docm" } else { "docx" })
            }
            Vista::Hoja(_) => {
                if !self.poder_editar() {
                    return Err(self.pestanas[i].nota.clone().unwrap_or_else(|| "no se puede leer entero".into()));
                }
                if self.pestanas[i].editor.as_ref().is_some_and(|e| e.es_csv()) {
                    return Err("un CSV no puede ser plantilla: guárdalo antes como libro de Excel".into());
                }
                (self.pestanas[i].bytes()?, if matches!(propia.as_str(), "xlsm" | "xltm") { "xlsm" } else { "xlsx" })
            }
            _ => return Err("este documento no se puede guardar como plantilla".into()),
        };
        let (b, ext) = plantillas::a_plantilla(b, ext)?;
        let d = plantillas::carpeta().ok_or("no hay carpeta de plantillas")?;
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        // Never overwrites another template.
        let destino = (1..1000).map(|n| if n == 1 { d.join(format!("{nombre}.{ext}")) } else { d.join(format!("{nombre} ({n}).{ext}")) }).find(|r| !r.exists()).ok_or("ya hay demasiadas con ese nombre")?;
        crate::ajustes::escribir_atomico(&destino, &b).map_err(|e| e.to_string())?;
        Ok(destino)
    }

    // ---------- Drawing ----------

    pub(super) fn pintar_nombre_plantilla(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Dialogo::NombrePlantilla { campo, .. }) = &self.comun.dialogo else { return };
        let campo = campo.clone();
        let (w, h) = (480., 196.);
        let (x, y) = self.marco_dialogo(o, aw, ah, w, h, "Guardar como plantilla", t);
        self.rotulo(o, "Nombre", x + 22., y + 69., TAM, t.texto, false);
        self.pintar_campo_comun(o, &campo, [x + 96., y + 56., w - 118., 26.], t);
        let donde = plantillas::carpeta().map(|d| format!("Se guarda en {}", d.display())).unwrap_or_default();
        self.recortado(o, &donde, x + 22., y + 104., w - 44., 12.5, t.tenue);
        let mut bx = x + w - 20.;
        for (s, a, principal) in [("Cancelar", Op::Cerrar, false), ("Guardar", Op::PlantillaAceptar, true)] {
            bx -= self.ancho(s, TAM, false) + 28.;
            self.boton_dialogo(o, s, bx, y + h - 46., principal, Accion::Comun(a), t);
            bx -= 8.;
        }
    }
    pub(super) fn pintar_plantillas(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Dialogo::Plantillas(g)) = &self.comun.dialogo else { return };
        let (grupo, pestanas, desde) = (g.grupo, g.pestanas, g.desde);
        // Built-in first, then the user's.
        let tarjetas: Vec<(String, Option<Boceto>, Op)> = INTEGRADAS
            .iter()
            .enumerate()
            .filter(|(_, p)| p.tipo == grupo)
            .map(|(i, p)| (p.nombre.to_string(), Some(p.boceto), Op::Integrada(i as u8)))
            .chain(g.propias.iter().enumerate().filter(|(_, p)| p.tipo == grupo).take(u16::MAX as usize).map(|(i, p)| (p.nombre.clone(), None, Op::Propia(i as u16))))
            .collect();
        let exts: Vec<String> = g.propias.iter().filter(|p| p.tipo == grupo).map(|p| p.ruta.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default()).collect();
        let (w, h) = ((aw - 40.).min(860.), (ah - 40.).min(600.));
        let (x, y) = self.marco_dialogo(o, aw, ah, w, h, "Nuevo desde plantilla", t);
        let mut arriba = y + 50.;
        if pestanas {
            let mut bx = x + 20.;
            for (i, tp) in Tipo::TODOS.iter().enumerate() {
                let s = tp.nombre();
                let bw = self.ancho(s, TAM, false) + 24.;
                let c = [bx, arriba, bw, 28.];
                let si = *tp == grupo;
                if si || dentro(c, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if si { t.cabecera_activa } else { t.encima } });
                }
                if si {
                    o.push(Orden::Rect { x: c[0], y: c[1] + 26., w: c[2], h: 2., color: t.acento });
                }
                self.rotulo(o, s, bx + 12., arriba + 14., TAM, t.texto, false);
                self.zonas.push((c, Accion::Comun(Op::Grupo(i as u8))));
                bx += bw + 6.;
            }
            arriba += 40.;
        }
        let area = [x + 12., arriba, w - 24., (y + h - 62. - arriba).max(10.)];
        let cols = (((area[2] + HUECO) / (TARJETA.0 + HUECO)).floor() as usize).max(1);
        let margen = (area[2] - cols as f32 * (TARJETA.0 + HUECO) + HUECO) / 2.;
        let filas = tarjetas.len().div_ceil(cols) + if exts.is_empty() { 1 } else { 0 };
        let total = filas as f32 * (TARJETA.1 + HUECO);
        if let Some(Dialogo::Plantillas(g)) = &mut self.comun.dialogo {
            g.max = total - area[3];
            g.desde = g.desde.min(g.max.max(0.));
        }
        o.push(Orden::Recorte { x: area[0], y: area[1], w: area[2], h: area[3] });
        for (k, (nombre, boceto, op)) in tarjetas.iter().enumerate() {
            let (f, c) = (k / cols, k % cols);
            let cx = area[0] + margen + c as f32 * (TARJETA.0 + HUECO);
            let cy = area[1] + 6. + f as f32 * (TARJETA.1 + HUECO) - desde;
            if cy + TARJETA.1 < area[1] || cy > area[1] + area[3] {
                continue;
            }
            let caja = [cx, cy, TARJETA.0, TARJETA.1];
            let encima = dentro(caja, self.raton.0, self.raton.1) && dentro(area, self.raton.0, self.raton.1);
            if encima {
                o.push(Orden::Rect { x: cx - 4., y: cy - 4., w: TARJETA.0 + 8., h: TARJETA.1 + 8., color: t.encima });
            }
            let miniatura = [cx, cy, TARJETA.0, 156.];
            match boceto {
                Some(b) => boceto_de(o, *b, miniatura, &mut self.fuentes),
                None => {
                    let e = match op {
                        Op::Propia(_) => exts.get(k - tarjetas.iter().filter(|x| x.1.is_some()).count()).cloned().unwrap_or_default(),
                        _ => String::new(),
                    };
                    propia(o, miniatura, &e, &mut self.fuentes);
                }
            }
            self.recortado(o, nombre, cx + 4., cy + 176., TARJETA.0 - 8., TAM, t.texto);
            // Only the visible part can be clicked.
            let y0 = caja[1].max(area[1]);
            let y1 = (caja[1] + caja[3]).min(area[1] + area[3]);
            if y1 > y0 {
                self.zonas.push(([caja[0], y0, caja[2], y1 - y0], Accion::Comun(*op)));
            }
        }
        if exts.is_empty() {
            let yy = area[1] + 6. + tarjetas.len().div_ceil(cols) as f32 * (TARJETA.1 + HUECO) - desde;
            self.rotulo(o, "Aquí saldrán también tus plantillas: guárdalas con Archivo > Guardar como plantilla", area[0] + margen, yy + 12., 13., t.tenue, false);
        }
        o.push(Orden::FinRecorte);
        let carpeta = plantillas::carpeta().map(|d| format!("Tus plantillas: {}", d.display())).unwrap_or_default();
        let yb = y + h - 46.;
        let mut bx = x + w - 20.;
        for (s, a) in [("Cancelar", Op::Cerrar), ("Abrir la carpeta", Op::CarpetaPlantillas)] {
            bx -= self.ancho(s, TAM, false) + 28.;
            self.boton_dialogo(o, s, bx, yb, false, Accion::Comun(a), t);
            bx -= 8.;
        }
        self.recortado(o, &carpeta, x + 22., yb + 15., (bx - x - 30.).max(10.), 12.5, t.tenue);
    }
}

// ---------- Thumbnails ----------
// Drawn with a few strokes: they say what each template looks like without opening it.

const PAPEL: u32 = 0xFFFFFF;
const BORDE: u32 = 0xC3C8CE;
const LINEA: u32 = 0xC4CAD2;
const OSCURO: u32 = 0x1F3864;
const ACENTO: u32 = 0x2F5496;
const CLARITO: u32 = 0xDDEBF7;

fn rect(o: &mut Vec<Orden>, x: f32, y: f32, w: f32, h: f32, color: u32) {
    o.push(Orden::Rect { x, y, w, h, color });
}
/// Lines of text of a paragraph, the last one shorter.
fn parrafo(o: &mut Vec<Orden>, x: f32, y: f32, w: f32, n: usize) -> f32 {
    for i in 0..n {
        let ancho = if i + 1 == n && n > 1 { w * 0.6 } else { w };
        rect(o, x, y + i as f32 * 5., ancho, 2., LINEA);
    }
    y + n as f32 * 5. + 3.
}
fn rejilla(o: &mut Vec<Orden>, x: f32, y: f32, w: f32, filas: usize, cols: &[f32], alto: f32, cabecera: u32) {
    rect(o, x, y, w, alto, cabecera);
    for f in 0..=filas {
        rect(o, x, y + f as f32 * alto, w, 0.7, BORDE);
    }
    let mut cx = x;
    for c in cols {
        rect(o, cx, y, 0.7, filas as f32 * alto, BORDE);
        cx += w * c;
    }
    rect(o, x + w - 0.7, y, 0.7, filas as f32 * alto, BORDE);
}
fn letras(o: &mut Vec<Orden>, f: &mut Fuentes, s: &str, x: f32, y: f32, tam: f32, color: u32) {
    let c = f.buscar("Carlito", true, false);
    let forma = f.formar(&c, s);
    o.push(Orden::Texto { x, y, tam, color, forma, giro: 0. });
}
/// A sheet of paper centred in `caja`; `apaisada` for landscape. Returns its box.
fn hoja_de_papel(o: &mut Vec<Orden>, caja: Caja, apaisada: bool, fondo: u32) -> Caja {
    let (w, h) = if apaisada { (caja[2] - 6., (caja[2] - 6.) * 0.62) } else { (caja[3] * 0.72, caja[3] - 4.) };
    let (x, y) = (caja[0] + (caja[2] - w) / 2., caja[1] + (caja[3] - h) / 2.);
    o.push(Orden::Velo { x: x + 2., y: y + 2., w, h, color: 0, alfa: 0.12 });
    rect(o, x, y, w, h, fondo);
    o.extend(dibujo::marco(x, y, w, h, 1., BORDE));
    [x, y, w, h]
}
fn boceto_de(o: &mut Vec<Orden>, b: Boceto, caja: Caja, f: &mut Fuentes) {
    let apaisada = matches!(b, Boceto::Gastos | Boceto::Horario | Boceto::Clara | Boceto::Oscura);
    let fondo = if b == Boceto::Oscura { 0x1E2430 } else { PAPEL };
    let [x, y, w, h] = hoja_de_papel(o, caja, apaisada, fondo);
    let (m, an) = (w * 0.1, w * 0.8);
    match b {
        Boceto::Carta => {
            for i in 0..3 {
                rect(o, x + w - m - 38., y + 10. + i as f32 * 5., 38., 2., LINEA);
            }
            for i in 0..4 {
                rect(o, x + m, y + 32. + i as f32 * 5., 44., 2., LINEA);
            }
            rect(o, x + w - m - 32., y + 56., 32., 2., LINEA);
            rect(o, x + m, y + 64., 50., 2.5, OSCURO);
            let mut yy = y + 74.;
            for n in [3, 4, 3] {
                yy = parrafo(o, x + m, yy, an, n);
            }
            rect(o, x + m, y + h - 14., 30., 2., LINEA);
        }
        Boceto::Curriculum => {
            rect(o, x + m, y + 10., an * 0.7, 6., OSCURO);
            rect(o, x + m, y + 20., an * 0.5, 2.5, 0x7F8790);
            rect(o, x + m, y + 26., an, 1.5, LINEA);
            let mut yy = y + 36.;
            for n in [2, 4, 2, 2] {
                rect(o, x + m, yy, 28., 3., OSCURO);
                rect(o, x + m, yy + 5., an, 0.8, ACENTO);
                yy += 9.;
                for i in 0..n {
                    rect(o, x + m, yy + i as f32 * 5. - 0.5, 2.5, 2.5, ACENTO);
                    rect(o, x + m + 5., yy + i as f32 * 5., an - 5. - (i % 2) as f32 * 14., 2., LINEA);
                }
                yy += n as f32 * 5. + 6.;
            }
        }
        Boceto::Informe => {
            rect(o, x + m, y + 12., an * 0.75, 6., OSCURO);
            rect(o, x + m, y + 22., an * 0.5, 2.5, 0x7F8790);
            let mut yy = y + 32.;
            for (k, n) in [2, 2].iter().enumerate() {
                rect(o, x + m, yy, 34., 3., ACENTO);
                yy = parrafo(o, x + m, yy + 6., an, *n);
                if k == 1 {
                    rejilla(o, x + m, yy, an, 4, &[0.33, 0.33], 5., CLARITO);
                    yy += 24.;
                }
            }
            rect(o, x + m, yy, 34., 3., ACENTO);
            yy = parrafo(o, x + m, yy + 6., an, 3);
            rect(o, x + m, yy, 34., 3., ACENTO);
            parrafo(o, x + m, yy + 6., an, 2);
        }
        Boceto::Fax => {
            letras(o, f, "FAX", x + m, y + 22., 15., OSCURO);
            rect(o, x + m, y + 26., an, 1.2, OSCURO);
            rejilla(o, x + m, y + 32., an, 6, &[0.3], 6., PAPEL);
            rect(o, x + m, y + 72., an, 2., LINEA);
            rect(o, x + m, y + 82., 30., 3., ACENTO);
            parrafo(o, x + m, y + 90., an, 5);
        }
        Boceto::Factura | Boceto::Presupuesto => {
            let t = if b == Boceto::Factura { "FACTURA" } else { "PRESUPUESTO" };
            letras(o, f, t, x + m, y + 15., 8., OSCURO);
            for i in 0..2 {
                rect(o, x + w - m - 26., y + 8. + i as f32 * 6., 26., 3.5, BORDE);
            }
            for i in 0..4 {
                rect(o, x + m, y + 24. + i as f32 * 4.5, 36., 1.8, LINEA);
            }
            for i in 0..3 {
                rect(o, x + m, y + 46. + i as f32 * 4.5, 30., 1.8, LINEA);
            }
            let cols: &[f32] = if b == Boceto::Factura { &[0.5, 0.15, 0.17] } else { &[0.42, 0.14, 0.16, 0.12] };
            rejilla(o, x + m, y + 64., an, 12, cols, 4.8, OSCURO);
            for i in 0..4 {
                rect(o, x + m + an * 0.6, y + 126. + i as f32 * 4.5, an * 0.4, 3.5, if i == 3 { CLARITO } else { PAPEL });
                o.extend(dibujo::marco(x + m + an * 0.6, y + 126. + i as f32 * 4.5, an * 0.4, 3.5, 0.5, BORDE));
            }
        }
        Boceto::Gastos => {
            rect(o, x + 6., y + 6., w * 0.45, 4., OSCURO);
            let cols: Vec<f32> = std::iter::once(0.2).chain(std::iter::repeat_n(0.8 / 14., 13)).collect();
            rejilla(o, x + 6., y + 16., w - 12., 17, &cols, 3.8, OSCURO);
            rect(o, x + 6.7, y + 16. + 3.8, w - 13.4, 3.1, CLARITO);
            for k in 14..17 {
                rect(o, x + 6.7, y + 16. + k as f32 * 3.8 + 0.7, w - 13.4, 3.1, CLARITO);
            }
        }
        Boceto::Horario => {
            rect(o, x + 6., y + 6., w * 0.4, 4., OSCURO);
            let cols: Vec<f32> = std::iter::once(0.1).chain(std::iter::repeat_n(0.9 / 7., 7)).collect();
            rejilla(o, x + 6., y + 16., w - 12., 14, &cols, 4.6, OSCURO);
            let paso = (w - 12.) * 0.9 / 7.;
            for (d, f0, n, color) in [(0, 2, 2, 0xF4B6B6), (2, 2, 2, 0xF4B6B6), (1, 5, 3, 0xC6E0B4), (3, 5, 3, 0xC6E0B4), (4, 1, 2, 0xFFE699), (5, 8, 3, 0xBDD7EE)] {
                rect(o, x + 6. + (w - 12.) * 0.1 + d as f32 * paso + 1., y + 16. + f0 as f32 * 4.6 + 1., paso - 2., n as f32 * 4.6 - 2., color);
            }
        }
        Boceto::Clara | Boceto::Oscura => {
            let (titulo, sub, acento) = if b == Boceto::Clara { (0x404040, 0xA6A6A6, 0x1F6FD4) } else { (0xFFFFFF, 0x8C96A5, 0x4FA3E0) };
            rect(o, x + w * 0.2, y + h * 0.36, w * 0.6, 7., titulo);
            rect(o, x + w * 0.3, y + h * 0.36 + 13., w * 0.4, 3., sub);
            rect(o, x, y + h - 4., w, 4., acento);
        }
    }
}
/// The user's template: a sheet with its corner folded and its extension.
fn propia(o: &mut Vec<Orden>, caja: Caja, ext: &str, f: &mut Fuentes) {
    let [x, y, w, h] = hoja_de_papel(o, caja, false, PAPEL);
    let d = 18.;
    o.push(Orden::Poligono { puntos: vec![(x + w - d, y), (x + w, y + d), (x + w - d, y + d)], color: 0xE6E8EB });
    o.push(Orden::Rect { x: x + w - d, y: y - 1., w: d + 1., h: 1., color: 0xF0F2F5 });
    for i in 0..6 {
        rect(o, x + w * 0.15, y + 30. + i as f32 * 7., w * if i % 3 == 2 { 0.45 } else { 0.7 }, 2., LINEA);
    }
    let c = f.buscar("Carlito", true, false);
    let forma = f.formar(&c, ext);
    let ancho = forma.ancho * 13.;
    o.push(Orden::Rect { x: x + (w - ancho) / 2. - 6., y: y + h - 34., w: ancho + 12., h: 18., color: ACENTO });
    o.push(Orden::Texto { x: x + (w - ancho) / 2., y: y + h - 20.5, tam: 13., color: 0xFFFFFF, forma, giro: 0. });
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    #[test]
    fn galeria_y_documentos_nuevos() {
        let mut b = Banco::nuevo();
        b.app.abrir_plantillas(Some(Tipo::Abaco));
        b.pintar();
        // Outside a component window, a tab for each one.
        assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Grupo(2))));
        let factura = INTEGRADAS.iter().position(|p| p.boceto == Boceto::Factura).unwrap() as u8;
        b.accion(Accion::Comun(Op::Integrada(factura)));
        assert!(b.app.comun.dialogo.is_none());
        let p = &b.app.pestanas[0];
        assert_eq!(p.titulo, "Factura 1");
        assert!(p.ruta.as_os_str().is_empty(), "sin título: guardar pregunta dónde");
        assert!(matches!(p.vista, Vista::Hoja(_)) && p.editor.is_some() && !p.cambiado());
        // Folio, from the tab.
        b.app.abrir_plantillas(None);
        b.pintar();
        b.accion(Accion::Comun(Op::Grupo(0)));
        let carta = INTEGRADAS.iter().position(|p| p.boceto == Boceto::Carta).unwrap() as u8;
        b.accion(Accion::Comun(Op::Integrada(carta)));
        assert_eq!(b.app.pestanas[1].titulo, "Carta formal 1");
        assert!(matches!(b.app.pestanas[1].vista, Vista::Word(_)));
        // In a component window, only its own.
        b.app.suite.componente = Componente::Folio;
        b.app.abrir_plantillas(Some(Tipo::Abaco));
        b.pintar();
        assert!(!b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Grupo(1))));
        assert!(!b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Integrada(factura))));
        assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Integrada(carta))));
        b.tecla(Tecla::Esc, false);
        assert!(b.app.comun.dialogo.is_none());
    }

    #[test]
    fn desde_el_lanzador_cada_una_a_su_ventana() {
        let mut b = Banco::nuevo();
        b.app.suite.componente = Componente::Folio;
        b.app.abrir(crate::reparto::PLANTILLAS.into());
        b.pintar();
        assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Grupo(1))), "con una pestaña por componente");
        // A RustyWriter one stays here.
        let carta = INTEGRADAS.iter().position(|p| p.boceto == Boceto::Carta).unwrap() as u8;
        b.accion(Accion::Comun(Op::Integrada(carta)));
        assert_eq!(b.app.pestanas.len(), 1);
        // A RustyCalc one goes to its window as a template file.
        b.app.abrir(crate::reparto::PLANTILLAS.into());
        b.pintar();
        b.accion(Accion::Comun(Op::Grupo(1)));
        let factura = INTEGRADAS.iter().position(|p| p.boceto == Boceto::Factura).unwrap() as u8;
        b.accion(Accion::Comun(Op::Integrada(factura)));
        assert_eq!(b.app.pestanas.len(), 1);
        let pasado = (0..200).find_map(|_| {
            let v = crate::reparto::PASADOS.lock().unwrap().iter().find(|(c, v)| *c == Componente::Abaco && v.iter().any(|r| r.ends_with("Factura.xltx"))).map(|x| x.1[0].clone());
            v.or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            })
        });
        let r = pasado.expect("la factura va a RustyCalc");
        assert!(plantillas::es_plantilla(&r) && r.is_file());
        std::fs::remove_dir_all(r.parent().unwrap()).ok();
    }

    #[test]
    fn presentaciones_desde_plantilla_y_su_copia() {
        let d = std::env::temp_dir().join(format!("oficina-ui-recup-laminas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut b = Banco::nuevo();
        b.app.iniciar_recuperacion_con(crate::recuperacion::Almacen::nuevo(d.clone()));
        b.app.abrir_plantillas(Some(Tipo::Proyector));
        let oscura = INTEGRADAS.iter().position(|p| p.boceto == Boceto::Oscura).unwrap() as u8;
        b.accion(Accion::Comun(Op::Integrada(oscura)));
        let p = &b.app.pestanas[0];
        assert_eq!(p.titulo, "Presentación oscura 1");
        assert!(p.ruta.as_os_str().is_empty() && !p.cambiado());
        let Vista::Laminas(v) = &p.vista else { panic!("no es una presentación editable") };
        assert_eq!(v.num(), 1);
        // A new slide is a change: it gets its recovery copy.
        b.app.tecla(Tecla::Letra('m'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(b.app.pestanas[0].cambiado());
        b.pintar();
        b.app.comun.recup.actividad = None;
        b.app.recuperacion_tick();
        b.app.comun.recup.almacen.as_mut().unwrap().esperar(std::time::Duration::from_secs(5));
        let id = b.app.pestanas[0].id;
        assert!(d.join(format!("{}-{id}.pptx", std::process::id())).exists());
        // Saving asks where, as a .pptx.
        let o = b.app.guardar(Tras::Nada);
        assert!(matches!(&o, Some(Orden2::GuardarComo { nombre, .. }) if nombre == "Presentación oscura 1.pptx"), "{o:?}");
        b.app.terminar_recuperacion();
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn abrir_una_plantilla_crea_un_documento_nuevo() {
        let d = std::env::temp_dir().join(format!("oficina-ui-plantilla-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (pl, ext) = plantillas::a_plantilla(plantillas::integrada(Boceto::Informe, &Default::default()), "docx").unwrap();
        let r = d.join(format!("Mi informe.{ext}"));
        std::fs::write(&r, &pl).unwrap();
        let mut b = Banco::nuevo();
        b.app.abrir(r.clone());
        let p = &b.app.pestanas[0];
        assert_eq!(p.titulo, "Mi informe 1");
        assert!(p.ruta.as_os_str().is_empty());
        // Saving asks where: the template is never overwritten.
        let o = b.app.guardar(Tras::Nada);
        assert!(matches!(&o, Some(Orden2::GuardarComo { nombre, .. }) if nombre == "Mi informe 1.docx"), "{o:?}");
        assert_eq!(std::fs::read(&r).unwrap(), pl);
        // A broken template says so in its own tab.
        let roto = d.join("rota.xltx");
        std::fs::write(&roto, b"no es un zip").unwrap();
        b.app.abrir(roto);
        assert!(matches!(b.app.pestanas[1].vista, Vista::Error(_)));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
