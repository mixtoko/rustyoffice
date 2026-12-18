//! Mail merge: a panel to the right of a document to pick the data, insert fields, preview each
//! record and generate the letters.
mod hilos;
use super::*;
use documento::combinar::{Datos, Origen};
pub(crate) use hilos::dialogo;

const ANCHO: f32 = 330.;
const FILA: f32 = 22.;

/// Panel commands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Oc {
    Nada,
    Abrir,
    Cerrar,
    Elegir,
    Hoja(i8),
    Insertar(u16),
    MenuFiltro,
    FiltroCampo(u16),
    Marcar(u32),
    Todos(bool),
    Previa,
    Registro(i8),
    Generar(Que),
    MenuNombre,
    NombreCampo(u16),
    Cancelar,
}
/// What to pick or generate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Que {
    Datos,
    /// A new, unsaved document.
    Documento,
    Pdf,
    /// One PDF per record in a folder.
    Carpeta,
}
/// Dialog the window has to open.
#[derive(Clone, PartialEq, Debug)]
pub struct Pide {
    pub id: u64,
    pub que: Que,
    pub nombre: String,
    pub carpeta: Option<PathBuf>,
}
pub enum Mensaje {
    Datos { pestana: u64, num: u64, r: Result<hilos::Cargado, String> },
    Elegido(u64, Que, PathBuf),
    Avance(u64, usize, usize),
    Hecho(u64, Result<hilos::Hecho, String>),
}

struct Trabajo {
    parar: Arc<AtomicBool>,
    hechos: usize,
    total: usize,
    que: Que,
}
pub(super) struct Panel {
    pestana: u64,
    origen: Option<Origen>,
    hojas: Vec<String>,
    datos: Option<Arc<Datos>>,
    /// Data read in progress: only the latest one counts.
    num: u64,
    cargando: bool,
    marcados: Vec<bool>,
    filtro_campo: usize,
    pub filtro: Campo,
    /// Rows that pass the filter, and the ticked ones among them.
    pasan: Vec<u32>,
    elegidos: Vec<u32>,
    desde: usize,
    /// Index in `elegidos` of the previewed record.
    registro: usize,
    nombre_campo: usize,
    trabajo: Option<Trabajo>,
    nota: Option<String>,
    lista: Caja,
}
impl Panel {
    fn nuevo(pestana: u64) -> Panel {
        Panel {
            pestana,
            origen: None,
            hojas: vec![],
            datos: None,
            num: 0,
            cargando: false,
            marcados: vec![],
            filtro_campo: 0,
            filtro: Campo::default(),
            pasan: vec![],
            elegidos: vec![],
            desde: 0,
            registro: 0,
            nombre_campo: 0,
            trabajo: None,
            nota: None,
            lista: [0.; 4],
        }
    }
    /// Reapplies the filter and ticks. Only after a change, never while drawing.
    fn refiltrar(&mut self) {
        let Some(d) = &self.datos else { return };
        let aguja = self.filtro.texto.trim().to_lowercase();
        let c = self.filtro_campo.min(d.campos.len().saturating_sub(1));
        self.pasan = (0..d.filas() as u32).filter(|f| aguja.is_empty() || d.celda(*f as usize, c).to_lowercase().contains(&aguja)).collect();
        self.remarcar();
    }
    fn remarcar(&mut self) {
        self.elegidos = self.pasan.iter().copied().filter(|f| self.marcados.get(*f as usize).copied().unwrap_or(false)).collect();
        self.registro = self.registro.min(self.elegidos.len().saturating_sub(1));
        self.desde = self.desde.min(self.pasan.len().saturating_sub(1));
    }
    /// Row text in the list: its first non-empty values.
    fn resumen(d: &Datos, f: usize) -> String {
        let v: Vec<&str> = (0..d.campos.len()).map(|c| d.celda(f, c).trim()).filter(|s| !s.is_empty()).take(3).collect();
        let s = v.join(" · ").replace(['\n', '\t'], " ");
        if s.is_empty() { "(vacía)".into() } else { s }
    }
}
fn nombre(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl App {
    fn combinar_aqui(&self) -> bool {
        let Some(p) = &self.combinar else { return false };
        self.pestanas.get(self.actual).is_some_and(|x| x.id == p.pestana && matches!(&x.vista, Vista::Word(v) if v.laminas.is_none()))
    }
    /// Width the panel takes to the right of the document.
    pub(super) fn ancho_correspondencia(&self, aw: f32) -> f32 {
        if self.combinar_aqui() { ANCHO.min(aw * 0.45).floor() } else { 0. }
    }
    /// Something is being read or generated.
    pub(super) fn combinando(&self) -> bool {
        self.combinar.as_ref().is_some_and(|p| p.cargando || p.trabajo.is_some())
    }
    fn vista_de_combinar(&mut self, id: u64) -> Option<&mut VistaWord> {
        match self.pestanas.iter_mut().find(|p| p.id == id).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) => Some(v),
            _ => None,
        }
    }
    fn nota_combinar(&mut self, s: impl Into<String>) {
        if let Some(p) = &mut self.combinar {
            p.nota = Some(s.into());
        }
    }

    /// Entry in the Tools menu, for text documents only.
    pub(super) fn opciones_correspondencia(&self, marca: &dyn Fn(bool, &str) -> String) -> Vec<barra::Opcion> {
        if !matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none()) {
            return vec![];
        }
        vec![raya(), op(marca(self.combinar_aqui(), "Combinar correspondencia…"), "", Accion::Correspondencia(Oc::Abrir))]
    }
    pub(super) fn orden_combinar(&mut self, o: Oc) -> Option<Orden2> {
        match o {
            Oc::Nada => {}
            Oc::Abrir => return self.abrir_combinar(),
            Oc::Cerrar => self.cerrar_combinar(),
            Oc::Elegir => {
                let id = self.combinar.as_ref()?.pestana;
                let carpeta = self.combinar.as_ref()?.origen.as_ref().and_then(|o| o.ruta.parent().map(Path::to_path_buf));
                return Some(Orden2::Combinar(Pide { id, que: Que::Datos, nombre: String::new(), carpeta }));
            }
            Oc::Hoja(d) => {
                let p = self.combinar.as_ref()?;
                let o = p.origen.clone()?;
                let n = p.hojas.len() as i32;
                let i = p.hojas.iter().position(|h| Some(h) == o.hoja.as_ref()).unwrap_or(0) as i32;
                if n > 1 {
                    let h = p.hojas[(i + d as i32).rem_euclid(n) as usize].clone();
                    self.cargar_combinar(o.ruta, Some(h));
                }
            }
            Oc::Insertar(i) => {
                let n = self.combinar.as_ref()?.datos.as_ref()?.campos.get(i as usize)?.clone();
                self.editar_word(|e, s| e.insertar_campo_combinar(s, &n));
            }
            Oc::MenuFiltro | Oc::MenuNombre => {
                let d = self.combinar.as_ref()?.datos.clone()?;
                let c = self.zonas.iter().find(|z| z.1 == Accion::Correspondencia(o)).map(|z| z.0)?;
                let f = |i: usize| if o == Oc::MenuFiltro { Oc::FiltroCampo(i as u16) } else { Oc::NombreCampo(i as u16) };
                let v = d.campos.iter().enumerate().take(200).map(|(i, c)| op(c.clone(), "", Accion::Correspondencia(f(i)))).collect();
                self.abrir_menu(c[0], c[1] + c[3] + 1., v);
            }
            Oc::FiltroCampo(i) => {
                let p = self.combinar.as_mut()?;
                p.filtro_campo = i as usize;
                p.refiltrar();
                self.foco = Some(Cual::Combinar);
                self.al_cambiar_registros();
            }
            Oc::NombreCampo(i) => self.combinar.as_mut()?.nombre_campo = i as usize,
            Oc::Marcar(f) => {
                let p = self.combinar.as_mut()?;
                if let Some(m) = p.marcados.get_mut(f as usize) {
                    *m = !*m;
                }
                p.remarcar();
                self.al_cambiar_registros();
            }
            Oc::Todos(si) => {
                let p = self.combinar.as_mut()?;
                for f in p.pasan.clone() {
                    p.marcados[f as usize] = si;
                }
                p.remarcar();
                self.al_cambiar_registros();
            }
            Oc::Previa => {
                let id = self.combinar.as_ref()?.pestana;
                if self.vista_de_combinar(id)?.fila_previa().is_some() {
                    self.vista_de_combinar(id)?.salir_previa();
                } else {
                    if let Err(e) = self.preparar_word() {
                        self.nota_combinar(e);
                        return None;
                    }
                    self.ver_registro_combinar();
                }
            }
            Oc::Registro(d) => {
                let p = self.combinar.as_mut()?;
                let n = p.elegidos.len();
                p.registro = (p.registro as i64 + d as i64).clamp(0, n.saturating_sub(1) as i64) as usize;
                // Keep it visible in the list.
                if let Some(f) = p.elegidos.get(p.registro) {
                    let k = p.pasan.partition_point(|x| x < f);
                    let filas = (p.lista[3] / FILA).floor().max(1.) as usize;
                    if k < p.desde || k >= p.desde + filas {
                        p.desde = k.saturating_sub(filas / 2);
                    }
                }
                self.al_cambiar_registros();
            }
            Oc::Generar(q) => return self.pedir_combinar(q),
            Oc::Cancelar => {
                if let Some(t) = self.combinar.as_ref().and_then(|p| p.trabajo.as_ref()) {
                    t.parar.store(true, Relaxed);
                }
            }
        }
        None
    }
    fn abrir_combinar(&mut self) -> Option<Orden2> {
        if !matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none()) {
            self.anotar("Combinar correspondencia es para documentos de texto");
            return None;
        }
        if let Err(e) = self.preparar_word() {
            self.anotar(e);
            return None;
        }
        let id = self.pestanas[self.actual].id;
        if self.combinar.as_ref().is_some_and(|p| p.pestana == id) {
            return None;
        }
        self.cerrar_combinar();
        let origen = self.vista_de_combinar(id)?.origen_combinar();
        self.combinar = Some(Box::new(Panel::nuevo(id)));
        let o = origen?;
        if o.ruta.is_file() {
            self.cargar_combinar(o.ruta, o.hoja);
            return None;
        }
        // The document was linked to data that is gone: ask for it again.
        self.nota_combinar(format!("No se encuentra {}: elige dónde están los datos", nombre(&o.ruta)));
        let carpeta = o.ruta.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
        Some(Orden2::Combinar(Pide { id, que: Que::Datos, nombre: String::new(), carpeta }))
    }
    fn cerrar_combinar(&mut self) {
        let Some(p) = self.combinar.take() else { return };
        if let Some(t) = &p.trabajo {
            t.parar.store(true, Relaxed);
        }
        if let Some(v) = self.vista_de_combinar(p.pestana) {
            v.salir_previa();
        }
        if self.foco == Some(Cual::Combinar) {
            self.foco = None;
        }
    }
    fn cargar_combinar(&mut self, ruta: PathBuf, hoja: Option<String>) {
        let em = self.emisor.clone();
        let Some(p) = &mut self.combinar else { return };
        p.num += 1;
        (p.cargando, p.nota) = (true, None);
        let (pestana, num) = (p.pestana, p.num);
        let hilo = move || {
            let r = catch_unwind(AssertUnwindSafe(|| hilos::cargar(&ruta, hoja.as_deref()))).unwrap_or_else(|_| Err("no se ha podido leer ese archivo".into()));
            em(Evento::Combinar(Mensaje::Datos { pestana, num, r }));
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(hilo).is_err() {
            p.cargando = false;
        }
    }
    /// After the chosen records change, the preview stays on one of them.
    fn al_cambiar_registros(&mut self) {
        let Some(id) = self.combinar.as_ref().map(|p| p.pestana) else { return };
        if self.vista_de_combinar(id).is_some_and(|v| v.fila_previa().is_some()) {
            self.ver_registro_combinar();
        }
    }
    fn ver_registro_combinar(&mut self) {
        let Some(p) = &self.combinar else { return };
        let (id, d) = (p.pestana, p.datos.clone());
        let fila = p.elegidos.get(p.registro).map(|f| *f as usize);
        let r = match (d, fila) {
            (Some(d), Some(f)) => match self.pestanas.iter_mut().find(|p| p.id == id).map(|p| &mut p.vista) {
                Some(Vista::Word(v)) => v.poner_previa(&mut self.fuentes, &d, f),
                _ => Ok(()),
            },
            (None, _) => Err("Primero elige los datos".to_string()),
            (_, None) => Err("No hay registros elegidos".to_string()),
        };
        if let Err(e) = r {
            self.nota_combinar(e);
        }
    }
    fn pedir_combinar(&mut self, q: Que) -> Option<Orden2> {
        let p = self.combinar.as_ref()?;
        if p.trabajo.is_some() {
            return None;
        }
        if p.datos.is_none() {
            self.nota_combinar("Primero elige los datos");
            return None;
        }
        if p.elegidos.is_empty() {
            self.nota_combinar("No hay registros elegidos");
            return None;
        }
        let id = p.pestana;
        let t = self.pestanas.iter().find(|x| x.id == id)?;
        let base = t.titulo.rsplit_once('.').map_or(t.titulo.as_str(), |x| x.0).to_string();
        let carpeta = t.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        match q {
            Que::Documento => {
                self.generar_combinar(q, None);
                None
            }
            Que::Pdf | Que::Carpeta => Some(Orden2::Combinar(Pide { id, que: q, nombre: format!("{base} combinado.pdf"), carpeta })),
            Que::Datos => None,
        }
    }
    fn generar_combinar(&mut self, q: Que, ruta: Option<PathBuf>) {
        let Some(p) = &self.combinar else { return };
        let (id, d, filas, campo) = (p.pestana, p.datos.clone(), p.elegidos.iter().map(|f| *f as usize).collect::<Vec<_>>(), p.nombre_campo);
        let Some(d) = d else { return };
        let titulo = self.pestanas.iter().find(|x| x.id == id).map(|x| x.titulo.rsplit_once('.').map_or(x.titulo.clone(), |t| t.0.to_string())).unwrap_or_default();
        let plantilla = match self.vista_de_combinar(id).map(|v| v.plantilla_combinar()) {
            Some(Ok(x)) => x,
            Some(Err(e)) => return self.nota_combinar(format!("No se puede combinar: {e}")),
            None => return,
        };
        if plantilla.campos.is_empty() {
            self.nota_combinar("Aviso: el documento no tiene campos, todas las copias serán iguales");
        }
        let destino = match (q, ruta) {
            (Que::Documento, _) => hilos::Destino::Documento,
            (Que::Pdf, Some(r)) => hilos::Destino::Pdf(r),
            (Que::Carpeta, Some(r)) => hilos::Destino::Carpeta(r, d.campos.get(campo).cloned().unwrap_or_default()),
            _ => return,
        };
        let parar = Arc::new(AtomicBool::new(false));
        let total = filas.len();
        hilos::generar(id, plantilla, d, filas, destino, titulo, parar.clone(), self.emisor.clone());
        if let Some(p) = &mut self.combinar {
            p.trabajo = Some(Trabajo { parar, hechos: 0, total, que: q });
            if !plantilla_vacia_avisada(&p.nota) {
                p.nota = None;
            }
        }
    }

    pub(super) fn evento_combinar(&mut self, m: Mensaje) -> Option<Orden2> {
        match m {
            Mensaje::Datos { pestana, num, r } => {
                let p = self.combinar.as_mut().filter(|p| p.pestana == pestana && p.num == num)?;
                p.cargando = false;
                match r {
                    Ok(c) => {
                        p.marcados = vec![true; c.datos.filas()];
                        (p.registro, p.desde, p.filtro_campo, p.nombre_campo) = (0, 0, 0, 0);
                        p.filtro = Campo::default();
                        p.nota = c.aviso.clone();
                        p.hojas = c.hojas;
                        p.datos = Some(c.datos);
                        p.origen = Some(c.origen.clone());
                        p.refiltrar();
                        // Linked like Word does: reopening it finds the data again.
                        let v = self.vista_de_combinar(pestana)?;
                        let previa = v.fila_previa().is_some();
                        v.salir_previa();
                        if let Err(e) = v.poner_origen_combinar(Some(&c.origen)) {
                            self.nota_combinar(format!("No se ha podido enlazar: {e}"));
                        }
                        if previa {
                            self.ver_registro_combinar();
                        }
                    }
                    Err(e) => p.nota = Some(e),
                }
            }
            Mensaje::Elegido(id, q, ruta) => {
                if self.combinar.as_ref().is_none_or(|p| p.pestana != id) {
                    return None;
                }
                match q {
                    Que::Datos => self.cargar_combinar(ruta, None),
                    q => self.generar_combinar(q, Some(ruta)),
                }
            }
            Mensaje::Avance(id, n, total) => {
                if let Some(t) = self.combinar.as_mut().filter(|p| p.pestana == id).and_then(|p| p.trabajo.as_mut()) {
                    (t.hechos, t.total) = (n, total);
                }
            }
            Mensaje::Hecho(id, r) => {
                let que = self.combinar.as_mut().filter(|p| p.pestana == id).and_then(|p| p.trabajo.take()).map(|t| t.que);
                match r {
                    Ok(hilos::Hecho::Documento(ed, n)) => {
                        let k = (1..).find(|k| !self.pestanas.iter().any(|p| p.titulo == format!("Combinado {k}"))).unwrap_or(1);
                        let mut v = VistaWord::nueva(vec![]);
                        v.poner_editor(*ed, &mut self.fuentes);
                        self.anadir_nueva(format!("Combinado {k}"), Vista::Word(Box::new(v)));
                        let s = if n == 1 { "1 copia".to_string() } else { format!("{n} copias") };
                        self.anotar(format!("Documento combinado con {s}: guárdalo donde quieras"));
                        self.nota_combinar(format!("Hecho: «Combinado {k}», {s}"));
                    }
                    Ok(hilos::Hecho::Pdf(r, n)) => self.nota_combinar(format!("PDF de {n} páginas guardado en {}", nombre(&r))),
                    Ok(hilos::Hecho::Carpeta(d, n)) => self.nota_combinar(format!("{n} PDF guardados en {}", nombre(&d))),
                    Err(e) if e == "cancelado" => self.nota_combinar("Cancelado"),
                    Err(e) => self.nota_combinar(format!("No se ha podido {}: {e}", if que == Some(Que::Documento) { "combinar" } else { "hacer el PDF" })),
                }
            }
        }
        None
    }

    // ---------- Input ----------

    pub(super) fn tecla_combinar(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        match k {
            Tecla::Esc | Tecla::Intro | Tecla::Tab => self.foco = None,
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                let p = self.combinar.as_mut()?;
                let antes = p.filtro.texto.clone();
                p.filtro.tecla(k, m, texto);
                if p.filtro.texto != antes {
                    p.desde = 0;
                    p.refiltrar();
                    self.al_cambiar_registros();
                }
            }
        }
        None
    }
    /// Pastes into the filter when it has focus.
    pub(super) fn pegar_combinar(&mut self, s: &str) -> bool {
        if self.foco != Some(Cual::Combinar) {
            return false;
        }
        if let Some(p) = &mut self.combinar {
            p.filtro.insertar(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>());
            p.refiltrar();
        }
        self.al_cambiar_registros();
        true
    }
    /// The wheel over the panel scrolls its list, not the document.
    pub(super) fn rodar_combinar(&mut self, dy: f64) -> bool {
        let (x, y) = self.raton;
        if !self.combinar_aqui() {
            return false;
        }
        let borde = self.contenido[0] + self.contenido[2] + ANCHO_DESP;
        let Some(p) = self.combinar.as_mut() else { return false };
        if dentro(p.lista, x, y) {
            let filas = (p.lista[3] / FILA).floor().max(1.) as usize;
            let max = p.pasan.len().saturating_sub(filas);
            p.desde = (p.desde as i64 + dy.signum() as i64 * 3).clamp(0, max as i64) as usize;
            return true;
        }
        x >= borde && y >= self.contenido[1]
    }

    // ---------- Drawing ----------

    pub(super) fn pintar_combinar(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let w = self.ancho_correspondencia(aw);
        let Some(p) = self.combinar.as_ref().filter(|_| w > 0.) else { return };
        let y0 = self.contenido[1];
        let (x0, alto) = (aw - w, (ah - ALTO_PIE - y0).max(0.));
        // What is needed, copied out of the panel so drawing can borrow self.
        let datos = p.datos.clone();
        let (filtro, foco) = (p.filtro.clone(), self.foco == Some(Cual::Combinar));
        let (cargando, nota, hojas, archivo) = (p.cargando, p.nota.clone(), p.hojas.len(), p.origen.as_ref().map(|o| (nombre(&o.ruta), o.hoja.clone().unwrap_or_default())));
        let (n_pasan, n_elegidos, registro, desde) = (p.pasan.len(), p.elegidos.len(), p.registro, p.desde);
        let trabajo = p.trabajo.as_ref().map(|t| (t.hechos, t.total, t.que));
        let (filtro_campo, nombre_campo) = (p.filtro_campo, p.nombre_campo);
        let previa = self.vista_de_combinar(self.combinar.as_ref().map_or(0, |p| p.pestana)).and_then(|v| v.fila_previa());
        let fila_vista = self.combinar.as_ref().and_then(|p| p.elegidos.get(registro)).copied();

        o.push(Orden::Rect { x: x0, y: y0, w, h: alto, color: t.barra });
        o.push(Orden::Rect { x: x0, y: y0, w: 1. / self.e, h: alto, color: t.linea });
        self.zonas.push(([x0, y0, w, alto], Accion::Correspondencia(Oc::Nada)));
        let (xi, wi) = (x0 + 12., w - 24.);
        let mut y = y0 + 6.;
        self.rotulo(o, "Combinar correspondencia", xi, y + 12., 15., t.texto, false);
        self.boton(o, "×", x0 + w - 32., y, 24., Accion::Correspondencia(Oc::Cerrar), t);
        y += 30.;
        let seccion = |s: &mut Self, o: &mut Vec<Orden>, txt: &str, y: f32| {
            s.rotulo(o, txt, xi, y + 8., 12., t.tenue, false);
            o.push(Orden::Rect { x: xi + s.ancho(txt, 12., false) + 6., y: y + 8., w: (wi - s.ancho(txt, 12., false) - 6.).max(0.), h: 1. / s.e, color: t.linea });
        };
        // Data.
        seccion(self, o, "Datos", y);
        y += 20.;
        let bw = self.boton(o, "Elegir…", xi, y, 26., Accion::Correspondencia(Oc::Elegir), t);
        o.extend(dibujo::marco(xi, y, bw, 26., 1. / self.e, t.linea));
        match &archivo {
            Some((a, _)) => self.recortado(o, a, xi + bw + 8., y + 13., wi - bw - 8., TAM, t.texto),
            None => self.recortado(o, "Excel, ODS o CSV", xi + bw + 8., y + 13., wi - bw - 8., TAM, t.tenue),
        }
        y += 30.;
        if hojas > 1 {
            let h = archivo.as_ref().map(|a| a.1.clone()).unwrap_or_default();
            let a = self.boton(o, "‹", xi, y, 24., Accion::Correspondencia(Oc::Hoja(-1)), t);
            self.recortado(o, &format!("Hoja: {h}"), xi + a + 4., y + 12., wi - 2. * a - 8., TAM, t.texto);
            self.boton(o, "›", xi + wi - a, y, 24., Accion::Correspondencia(Oc::Hoja(1)), t);
            y += 26.;
        }
        let estado = match (&datos, cargando) {
            (_, true) => "Leyendo los datos…".to_string(),
            (Some(d), _) => format!("{} registros, {} elegidos", d.filas(), n_elegidos),
            (None, _) => "La primera fila da los nombres de los campos".to_string(),
        };
        self.recortado(o, &estado, xi, y + 9., wi, 13., t.tenue);
        y += 22.;
        let Some(d) = datos.filter(|_| !cargando) else {
            self.pie_combinar(o, nota, xi, wi, y0 + alto, t);
            return;
        };
        // Fields: clicking one inserts it at the cursor.
        seccion(self, o, "Campos (se ponen en el cursor)", y);
        y += 20.;
        let mut x = xi;
        let mut lineas = 1;
        for (i, c) in d.campos.iter().enumerate() {
            let s = documento::combinar::rotulo(c);
            let cw = (self.ancho(&s, 13., false) + 12.).min(wi);
            if x + cw > xi + wi && x > xi {
                if lineas == 4 {
                    break;
                }
                (x, y, lineas) = (xi, y + 24., lineas + 1);
            }
            let caja = [x, y, cw, 21.];
            o.push(Orden::Rect { x, y, w: cw, h: 21., color: if dentro(caja, self.raton.0, self.raton.1) { t.encima } else { t.campo } });
            o.extend(dibujo::marco(x, y, cw, 21., 1. / self.e, t.linea));
            self.recortado(o, &s, x + 6., y + 10.5, cw - 10., 13., t.texto);
            self.zonas.push((caja, Accion::Correspondencia(Oc::Insertar(i as u16))));
            x += cw + 5.;
        }
        y += 30.;
        // Records, with their filter.
        seccion(self, o, "Registros", y);
        y += 20.;
        let campo = d.campos.get(filtro_campo).cloned().unwrap_or_default();
        let lw = (wi * 0.4).floor();
        let c = [xi, y, lw, 24.];
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1. / self.e, t.linea));
        self.recortado(o, &campo, xi + 6., y + 12., lw - 20., 13., t.texto);
        self.rotulo(o, "▾", xi + lw - 12., y + 12., 11., t.tenue, false);
        self.zonas.push((c, Accion::Correspondencia(Oc::MenuFiltro)));
        let c = [xi + lw + 6., y, wi - lw - 6., 24.];
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
        if filtro.texto.is_empty() && !foco {
            self.rotulo(o, "Filtrar…", c[0] + 6., y + 12., 13., t.tenue, false);
        } else {
            let cara = self.fuentes.buscar("Carlito", false, false);
            let mut v = vec![];
            let e = self.pintar_campo(&mut v, &filtro, [c[0] + 5., c[1] + 1., c[2] - 10., c[3] - 2.], &cara, 13., t.texto, t);
            if !foco {
                v.remove(v.len() - 2);
            }
            o.extend(v);
            self.escritos.push((Cual::Combinar, e));
        }
        self.zonas.push((c, Accion::Campo(Cual::Combinar)));
        y += 30.;
        // Fixed at the bottom: preview and generate.
        let abajo = 150. + if trabajo.is_some() { 28. } else { 0. } + if nota.is_some() { 20. } else { 0. };
        let fin_lista = (y0 + alto - abajo).max(y + 3. * FILA + 28.);
        let filas = ((fin_lista - 28. - y) / FILA).floor().max(1.) as usize;
        let lista = [xi, y, wi, filas as f32 * FILA];
        o.push(Orden::Rect { x: lista[0], y: lista[1], w: lista[2], h: lista[3], color: t.campo });
        o.extend(dibujo::marco(lista[0], lista[1], lista[2], lista[3], 1. / self.e, t.linea));
        let ver: Vec<(u32, bool, String)> = {
            let p = self.combinar.as_ref().expect("panel");
            p.pasan.iter().skip(desde).take(filas).map(|f| (*f, p.marcados.get(*f as usize).copied().unwrap_or(false), Panel::resumen(&d, *f as usize))).collect()
        };
        for (k, (f, si, s)) in ver.iter().enumerate() {
            let fy = y + k as f32 * FILA;
            let caja = [xi, fy, wi, FILA];
            if previa.is_some() && fila_vista == Some(*f) {
                o.push(Orden::Rect { x: xi + 1., y: fy, w: wi - 2., h: FILA, color: t.cabecera_activa });
            } else if dentro(caja, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: xi + 1., y: fy, w: wi - 2., h: FILA, color: t.encima });
            }
            self.pintar_marca(o, [xi + 6., fy + 4., 14., 14.], *si, t);
            let n = format!("{}", f + 1);
            self.rotulo(o, &n, xi + 26., fy + 11., 12., t.tenue, false);
            self.recortado(o, s, xi + 60., fy + 11., wi - 66., 13., t.texto);
            self.zonas.push((caja, Accion::Correspondencia(Oc::Marcar(*f))));
        }
        if n_pasan == 0 {
            self.rotulo(o, "Ningún registro coincide", xi + 8., y + 11., 13., t.tenue, false);
        }
        if let Some(p) = self.combinar.as_mut() {
            p.lista = lista;
        }
        y += lista[3] + 3.;
        let a = self.boton(o, "Todos", xi, y, 24., Accion::Correspondencia(Oc::Todos(true)), t);
        self.boton(o, "Ninguno", xi + a + 4., y, 24., Accion::Correspondencia(Oc::Todos(false)), t);
        if n_pasan > filas {
            let s = format!("{}–{} de {}", desde + 1, (desde + filas).min(n_pasan), n_pasan);
            let sw = self.ancho(&s, 12., false);
            self.rotulo(o, &s, xi + wi - sw, y + 12., 12., t.tenue, false);
        }
        y = fin_lista;
        // Preview.
        seccion(self, o, "Vista previa", y);
        y += 20.;
        self.pintar_marca(o, [xi, y + 5., 14., 14.], previa.is_some(), t);
        self.rotulo(o, "Ver con datos", xi + 20., y + 12., TAM, t.texto, false);
        self.zonas.push(([xi - 4., y, 120., 24.], Accion::Correspondencia(Oc::Previa)));
        if n_elegidos > 0 {
            let s = format!("{} de {}", registro + 1, n_elegidos);
            let sw = self.ancho(&s, TAM, false);
            let b = self.boton(o, "›", xi + wi - 24., y, 24., Accion::Correspondencia(Oc::Registro(1)), t);
            self.rotulo(o, &s, xi + wi - b - 6. - sw, y + 12., TAM, t.texto, false);
            self.boton(o, "‹", xi + wi - b - 12. - sw - 24., y, 24., Accion::Correspondencia(Oc::Registro(-1)), t);
        }
        y += 32.;
        // Generate.
        seccion(self, o, "Generar", y);
        y += 20.;
        let mut x = xi;
        for (s, q) in [("Documento", Que::Documento), ("PDF…", Que::Pdf), ("PDF por registro…", Que::Carpeta)] {
            let bw = self.boton(o, s, x, y, 26., Accion::Correspondencia(Oc::Generar(q)), t);
            o.extend(dibujo::marco(x, y, bw, 26., 1. / self.e, t.linea));
            x += bw + 5.;
        }
        y += 32.;
        self.rotulo(o, "Nombre de cada PDF:", xi, y + 12., 13., t.tenue, false);
        let nx = xi + self.ancho("Nombre de cada PDF:", 13., false) + 8.;
        let c = [nx, y, (xi + wi - nx).max(40.), 24.];
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1. / self.e, t.linea));
        self.recortado(o, d.campos.get(nombre_campo).map_or("", |s| s.as_str()), c[0] + 6., y + 12., c[2] - 22., 13., t.texto);
        self.rotulo(o, "▾", c[0] + c[2] - 12., y + 12., 11., t.tenue, false);
        self.zonas.push((c, Accion::Correspondencia(Oc::MenuNombre)));
        y += 30.;
        if let Some((h, total, _)) = trabajo {
            let bw = self.ancho("Cancelar", TAM, false) + 20.;
            let bx = [xi, y + 8., wi - bw - 8., 8.];
            o.push(Orden::Rect { x: bx[0], y: bx[1], w: bx[2], h: bx[3], color: t.campo });
            o.push(Orden::Rect { x: bx[0], y: bx[1], w: bx[2] * h as f32 / total.max(1) as f32, h: bx[3], color: t.acento });
            o.extend(dibujo::marco(bx[0], bx[1], bx[2], bx[3], 1. / self.e, t.linea));
            self.boton(o, "Cancelar", xi + wi - bw, y, 24., Accion::Correspondencia(Oc::Cancelar), t);
            let s = if h >= total { "Componiendo las páginas…".to_string() } else { format!("{h} de {total}") };
            self.recortado(o, &s, xi, y + 22., wi - bw, 12., t.tenue);
        }
        self.pie_combinar(o, nota, xi, wi, y0 + alto, t);
    }
    fn pie_combinar(&mut self, o: &mut Vec<Orden>, nota: Option<String>, xi: f32, wi: f32, abajo: f32, t: &Tema) {
        if let Some(n) = nota {
            self.recortado(o, &n, xi, abajo - 12., wi, 13., t.texto);
        }
    }
}
fn plantilla_vacia_avisada(n: &Option<String>) -> bool {
    n.as_deref().is_some_and(|n| n.starts_with("Aviso:"))
}

#[cfg(test)]
#[path = "correspondencia_pruebas.rs"]
mod pruebas;
