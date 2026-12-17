//! Estado de la aplicación y su interfaz, sin depender de la ventana.
use crate::vista_hoja::VistaHoja;
use crate::vista_word::VistaWord;
use crate::{dentro, libreoffice, Caja, Tema, CLARO, OSCURO};
use dibujo::{Fuentes, Lienzo, Orden, Pintor};
use hoja::Libro;
use maquetacion::Pagina;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

pub enum Evento {
    Abrir(Vec<PathBuf>),
    Libro(u64, Libro),
    Word(u64, Vec<Pagina>),
    /// Lectura terminada, con sus avisos.
    Listo(u64, Vec<String>),
    Fallo(u64, String),
    Convertido(u64, Result<PathBuf, String>),
    /// Resultado de la búsqueda número tal.
    Hallado(u64, Vec<(u32, u32)>),
    Oscuro(bool),
    Arrastrando(bool),
}
pub type Emisor = Arc<dyn Fn(Evento) + Send + Sync>;

/// Lo que la ventana debe hacer tras una entrada.
#[derive(Debug, PartialEq)]
pub enum Orden2 {
    Dialogo,
    Copiar(String),
    Pegar,
    Fuera(String),
    Salir,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tecla {
    Izq,
    Der,
    Arr,
    Aba,
    RePag,
    AvPag,
    Inicio,
    Fin,
    Intro,
    Esc,
    Borrar,
    Tab,
    F3,
    F5,
    Letra(char),
}
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub mayus: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Flecha,
    Mano,
    Texto,
    Celda,
}

pub enum Vista {
    Cargando,
    Error(String),
    /// Formato sin vista propia.
    Ajena(String),
    Hoja(Box<VistaHoja>),
    Word(Box<VistaWord>),
}
pub struct Pestana {
    id: u64,
    pub ruta: PathBuf,
    titulo: String,
    pub vista: Vista,
    pub avisos: Vec<String>,
    leyendo: bool,
    conversion: Option<Arc<AtomicBool>>,
    nota: Option<String>,
    cerrada: Arc<AtomicBool>,
    /// Fecha y tamaño del archivo al leerlo.
    sello: Option<Sello>,
    /// Se relee, y aún se ve la versión anterior.
    recargando: bool,
}
type Sello = (std::time::SystemTime, u64);
fn sello(p: &Path) -> Option<Sello> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Accion {
    Pestana(usize),
    Cerrar(usize),
    Abrir,
    Buscar,
    Libreoffice,
    Cancelar,
    Tema,
    Hoja(usize),
    RuedaHojas(i32),
    Zoom(i32),
    Ajustar,
    Avisos,
    Siguiente(i32),
    CerrarBusqueda,
    Barra(bool),
}
#[derive(Clone, Copy, PartialEq)]
enum Arrastre {
    No,
    Seleccion,
    Barra { vertical: bool, agarre: f32 },
}

pub struct App {
    pub pestanas: Vec<Pestana>,
    pub actual: usize,
    fuentes: Fuentes,
    pintor: Pintor,
    emisor: Emisor,
    sig: u64,
    pub oscuro: bool,
    zonas: Vec<(Caja, Accion)>,
    contenido: Caja,
    raton: (f32, f32),
    arrastre: Arrastre,
    pulsado: (f32, f32),
    busca: Option<String>,
    /// Número de la última búsqueda, y la que sigue en marcha en otro hilo.
    num_busca: u64,
    buscando: Option<Arc<AtomicBool>>,
    /// Dirección del enlace bajo el ratón.
    destino: Option<String>,
    ver_avisos: bool,
    soltando: bool,
    primera_hoja: usize,
    resumen: Option<((u64, usize, hoja::Rango), Option<String>)>,
    /// Escala a la que está preparada la interfaz.
    e: f32,
}

const ALTO_PEST: f32 = 34.;
const ALTO_BARRA: f32 = 36.;
const ALTO_FORMULA: f32 = 26.;
const ALTO_PIE: f32 = 26.;
const ANCHO_DESP: f32 = 12.;
const TAM: f32 = 14.;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Clase {
    Hoja,
    Csv,
    Word,
    Ajena,
    Desconocida,
}
pub fn clase(p: &Path) -> Clase {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xltx" | "xltm" => return Clase::Hoja,
        "docx" | "docm" | "dotx" | "dotm" => return Clase::Word,
        "csv" | "tsv" => return Clase::Csv,
        _ => {}
    }
    // Con otra extensión manda el contenido: hay .xls y .doc que por dentro son modernos.
    if let Ok(q) = ooxml::Paquete::abrir(p) {
        if q.existe("xl/workbook.xml") {
            return Clase::Hoja;
        }
        if q.existe("word/document.xml") {
            return Clase::Word;
        }
    }
    match ext.as_str() {
        "doc" | "dot" | "xls" | "xlt" | "xlsb" | "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "ppt" | "pps"
        | "rtf" | "fodt" | "fods" | "fodp" => Clase::Ajena,
        _ => Clase::Desconocida,
    }
}

fn leer(id: u64, ruta: &Path, emisor: &Emisor, cerrada: &AtomicBool) -> Result<Option<Vec<String>>, String> {
    let m = std::fs::metadata(ruta).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "El archivo no existe.".to_string(),
        std::io::ErrorKind::PermissionDenied => "No tienes permiso para leer este archivo.".to_string(),
        _ => format!("No se puede leer el archivo: {e}"),
    })?;
    if !m.is_file() {
        return Err("No es un archivo.".into());
    }
    let e = |e: ooxml::Error| e.to_string();
    let poner_fuentes = |avisos: &mut Vec<String>, f: &Fuentes| {
        avisos.extend(f.sustituidas.iter().map(|(a, b)| format!("la fuente {a} no está instalada: se usa {b}")));
    };
    match clase(ruta) {
        Clase::Hoja => {
            let l = Libro::abrir(ruta, &mut |l| {
                if !cerrada.load(Relaxed) {
                    emisor(Evento::Libro(id, l.clone()))
                }
            })
            .map_err(e)?;
            let mut avisos = l.avisos.clone();
            for h in &l.hojas {
                avisos.extend(h.avisos.iter().map(|a| format!("{}: {a}", h.nombre)));
            }
            let mut f = Fuentes::default();
            for x in &l.estilos.fuentes {
                f.buscar(&x.nombre, x.negrita, x.cursiva);
            }
            poner_fuentes(&mut avisos, &f);
            emisor(Evento::Libro(id, l));
            Ok(Some(avisos))
        }
        Clase::Csv => {
            let l = hoja::csv::abrir(ruta).map_err(e)?;
            let avisos = l.avisos.clone();
            emisor(Evento::Libro(id, l));
            Ok(Some(avisos))
        }
        Clase::Word => {
            let d = documento::Documento::abrir(ruta).map_err(e)?;
            let mut f = Fuentes::default();
            let p = maquetacion::maquetar_con(&d, &mut f, &mut |p| emisor(Evento::Word(id, p)));
            let mut avisos = d.avisos.clone();
            poner_fuentes(&mut avisos, &f);
            emisor(Evento::Word(id, p));
            Ok(Some(avisos))
        }
        Clase::Ajena => Ok(None),
        Clase::Desconocida => Err("Este tipo de archivo no se puede abrir.".into()),
    }
}

impl App {
    pub fn nueva(emisor: Emisor, oscuro: bool) -> App {
        App {
            pestanas: vec![],
            actual: 0,
            fuentes: Fuentes::default(),
            pintor: Pintor::default(),
            emisor,
            sig: 1,
            oscuro,
            zonas: vec![],
            contenido: [0.; 4],
            raton: (-1., -1.),
            arrastre: Arrastre::No,
            pulsado: (0., 0.),
            busca: None,
            num_busca: 0,
            buscando: None,
            destino: None,
            ver_avisos: false,
            soltando: false,
            primera_hoja: 0,
            resumen: None,
            e: 1.,
        }
    }
    fn tema(&self) -> &'static Tema {
        if self.oscuro { &OSCURO } else { &CLARO }
    }
    pub fn titulo(&self) -> String {
        self.pestanas.get(self.actual).map_or("Oficina".into(), |p| format!("{} - Oficina", p.titulo))
    }
    pub fn leyendo(&self) -> bool {
        self.buscando.is_some() || self.pestanas.iter().any(|p| p.leyendo || p.conversion.is_some())
    }
    /// Falta algo por dibujar: hay que volver a pintar en cuanto se pueda.
    pub fn incompleto(&self) -> bool {
        matches!(self.vista(), Some(Vista::Hoja(v)) if v.incompleto)
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        let ruta = std::path::absolute(&ruta).unwrap_or(ruta);
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if let Some(i) = self.pestanas.iter().position(|p| real(&p.ruta) == real(&ruta)) {
            if matches!(self.pestanas[i].vista, Vista::Error(_)) {
                self.cerrar(i);
            } else {
                self.elegir(i);
                return self.comprobar();
            }
        }
        let id = self.sig;
        self.sig += 1;
        let cerrada = Arc::new(AtomicBool::new(false));
        self.pestanas.push(Pestana {
            id,
            titulo: ruta.file_name().map_or_else(|| ruta.display().to_string(), |n| n.to_string_lossy().into_owned()),
            ruta: ruta.clone(),
            vista: Vista::Cargando,
            avisos: vec![],
            leyendo: true,
            conversion: None,
            nota: None,
            cerrada: cerrada.clone(),
            sello: sello(&ruta),
            recargando: false,
        });
        self.elegir(self.pestanas.len() - 1);
        self.lanzar(id, ruta, cerrada);
    }
    /// Relee la pestaña actual si el archivo ha cambiado.
    pub fn comprobar(&mut self) {
        let Some(p) = self.pestanas.get(self.actual).filter(|p| !p.leyendo) else { return };
        let s = sello(&p.ruta);
        if s.is_some() && s != p.sello {
            self.recargar();
        }
    }
    fn recargar(&mut self) {
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| !p.leyendo) else { return };
        p.cerrada = Arc::new(AtomicBool::new(false));
        (p.id, p.leyendo, p.sello, p.nota) = (self.sig, true, sello(&p.ruta), None);
        p.recargando = matches!(p.vista, Vista::Hoja(_) | Vista::Word(_));
        self.sig += 1;
        let (id, ruta, cerrada) = (p.id, p.ruta.clone(), p.cerrada.clone());
        self.lanzar(id, ruta, cerrada);
    }
    fn lanzar(&mut self, id: u64, ruta: PathBuf, cerrada: Arc<AtomicBool>) {
        let em = self.emisor.clone();
        let hilo = move || {
            // Un archivo raro nunca debe tumbar la aplicación.
            let r = catch_unwind(AssertUnwindSafe(|| leer(id, &ruta, &em, &cerrada)));
            em(match r {
                Ok(Ok(Some(a))) => Evento::Listo(id, a),
                Ok(Ok(None)) => Evento::Fallo(id, String::new()),
                Ok(Err(e)) => Evento::Fallo(id, e),
                Err(_) => Evento::Fallo(id, "El archivo tiene algo que Oficina no sabe leer.".into()),
            });
            // Devuelve al sistema la memoria usada solo durante la lectura.
            // SAFETY: función de glibc sin condiciones previas.
            unsafe { libc::malloc_trim(0) };
        };
        let creado = std::thread::Builder::new().stack_size(64 << 20).spawn(hilo);
        if creado.is_err() {
            (self.emisor)(Evento::Fallo(id, "No hay memoria para abrir el archivo.".into()));
        }
    }
    fn elegir(&mut self, i: usize) {
        self.actual = i.min(self.pestanas.len().saturating_sub(1));
        self.ver_avisos = false;
        self.primera_hoja = 0;
        self.destino = None;
        if self.busca.is_some() {
            self.rebuscar();
        }
    }
    fn cerrar(&mut self, i: usize) {
        if i >= self.pestanas.len() {
            return;
        }
        let p = self.pestanas.remove(i);
        p.cerrada.store(true, Relaxed);
        if let Some(c) = &p.conversion {
            c.store(true, Relaxed);
        }
        drop(p);
        self.pintor.vaciar_imagenes();
        self.resumen = None;
        // SAFETY: función de glibc sin condiciones previas.
        unsafe { libc::malloc_trim(0) };
        let n = if i < self.actual { self.actual - 1 } else { self.actual };
        self.elegir(n);
    }

    pub fn evento(&mut self, e: Evento) {
        let de = |v: &mut Vec<Pestana>, id| v.iter_mut().position(|p| p.id == id);
        match e {
            Evento::Abrir(v) => {
                self.soltando = false;
                v.into_iter().for_each(|p| self.abrir(p))
            }
            Evento::Libro(id, l) => {
                let Some(i) = de(&mut self.pestanas, id) else { return };
                self.pestanas[i].recargando = false;
                match &mut self.pestanas[i].vista {
                    Vista::Hoja(v) => v.actualizar(l),
                    v => *v = Vista::Hoja(Box::new(VistaHoja::nueva(l))),
                }
                self.resumen = None;
            }
            Evento::Word(id, p) => {
                let Some(i) = de(&mut self.pestanas, id) else { return };
                self.pestanas[i].recargando = false;
                match &mut self.pestanas[i].vista {
                    Vista::Word(v) => v.actualizar(p),
                    v => *v = Vista::Word(Box::new(VistaWord::nueva(p))),
                }
            }
            Evento::Listo(id, a) => {
                let Some(i) = de(&mut self.pestanas, id) else { return };
                let mut vistos = std::collections::HashSet::new();
                self.pestanas[i].avisos = a.into_iter().filter(|x| vistos.insert(x.clone())).collect();
                self.pestanas[i].leyendo = false;
                if self.busca.is_some() && i == self.actual {
                    self.rebuscar();
                }
            }
            Evento::Fallo(id, e) => {
                let Some(i) = de(&mut self.pestanas, id) else { return };
                let p = &mut self.pestanas[i];
                p.leyendo = false;
                if std::mem::take(&mut p.recargando) {
                    // Quizá se está guardando ahora mismo: se queda lo que había.
                    p.nota = Some("El archivo ha cambiado y no se puede leer: ves la versión anterior (F5 reintenta)".into());
                    return;
                }
                p.vista = if e.is_empty() { Vista::Ajena("Oficina todavía no tiene vista propia para este formato.".into()) } else { Vista::Error(e) };
            }
            Evento::Convertido(id, r) => {
                let Some(i) = de(&mut self.pestanas, id) else { return };
                let p = &mut self.pestanas[i];
                p.conversion = None;
                p.nota = match r {
                    Ok(f) => match libreoffice::abrir_fuera(f.as_os_str()) {
                        Ok(()) => Some("Abierto en el visor de PDF".into()),
                        Err(e) => Some(e),
                    },
                    Err(e) => Some(format!("Ver con LibreOffice: {e}")),
                };
            }
            Evento::Hallado(n, r) => {
                if n == self.num_busca && self.buscando.take().is_some() {
                    if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                        v.poner_hallazgos(r);
                    }
                }
            }
            Evento::Oscuro(o) => self.oscuro = o,
            Evento::Arrastrando(b) => self.soltando = b,
        }
    }

    // ---------- Dibujo ----------

    pub fn pintar(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        self.e = e;
        let t = self.tema();
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        self.zonas.clear();
        let mut l = Lienzo::nuevo(px, w, h);
        let mut y = ALTO_PEST + ALTO_BARRA;
        let es_hoja = matches!(self.vista(), Some(Vista::Hoja(_)));
        if es_hoja {
            y += ALTO_FORMULA;
        }
        let pie = if self.pestanas.is_empty() { 0. } else { ALTO_PIE };
        self.contenido = [0., y, (aw - ANCHO_DESP).max(1.), (ah - y - pie - ANCHO_DESP).max(1.)];
        l.rect(0., y * e, w as f32, (ah - y) * e, t.mesa);
        let area = self.contenido;
        // Un fallo al dibujar solo afecta a su pestaña.
        let r = catch_unwind(AssertUnwindSafe(|| match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.pintar(&mut l, &mut self.pintor, &mut self.fuentes, area, e, t),
            Some(Vista::Word(v)) => v.pintar(&mut l, &mut self.pintor, area, e, t),
            _ => {}
        }));
        if r.is_err() {
            l = Lienzo::nuevo(px, w, h);
            l.rect(0., y * e, w as f32, (ah - y) * e, t.mesa);
            self.pestanas[self.actual].vista = Vista::Error("No se puede mostrar este archivo.".into());
        }
        let mut o = vec![];
        self.centro(&mut o, t);
        self.barras(&mut o, t);
        self.arriba(&mut o, aw, t);
        if es_hoja {
            self.formula(&mut o, aw, t);
        }
        if pie > 0. {
            self.pie(&mut o, aw, ah, t);
        }
        if self.busca.is_some() {
            self.cuadro_busqueda(&mut o, aw, y, t);
        }
        if self.ver_avisos {
            self.lista_avisos(&mut o, aw, ah, t);
        }
        if let Some(d) = self.destino.clone() {
            // A la vista antes de pulsar: el texto de un enlace puede decir otra cosa.
            let w = (self.ancho(&d, TAM, false) + 20.).min(aw - 20.).max(20.);
            let c = [0., ah - pie - ANCHO_DESP - 26., w, 26.];
            o.push(Orden::Rect { x: c[0], y: c[1], w, h: c[3], color: t.barra });
            o.extend(dibujo::marco(c[0], c[1], w, c[3], 1., t.linea));
            self.recortado(&mut o, &d, 10., c[1] + 13., w - 20., TAM, t.texto);
        }
        if self.soltando {
            o.push(Orden::Velo { x: 0., y, w: aw, h: ah - y, color: t.acento, alfa: 0.25 });
            o.extend(dibujo::marco(0., y, aw, ah - y, 3., t.acento));
            self.rotulo(&mut o, "Suelta para abrir", aw / 2., y + (ah - y) / 2., 20., t.texto, true);
        }
        self.pintor.pintar(&mut l, &o, e, 0., 0.);
    }
    fn vista(&self) -> Option<&Vista> {
        self.pestanas.get(self.actual).map(|p| &p.vista)
    }
    fn ancho(&mut self, s: &str, tam: f32, negrita: bool) -> f32 {
        let c = self.fuentes.buscar("Carlito", negrita, false);
        self.fuentes.ancho(&c, s) * tam
    }
    #[allow(clippy::too_many_arguments)]
    fn rotulo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, tam: f32, color: u32, centro: bool) -> f32 {
        let c = self.fuentes.buscar("Carlito", false, false);
        let forma = self.fuentes.formar(&c, s);
        let w = forma.ancho * tam;
        let x = if centro { x - w / 2. } else { x };
        o.push(Orden::Texto { x, y: y + c.altura_x * tam * 0.62, tam, color, forma, giro: 0. });
        w
    }
    /// Texto recortado con puntos suspensivos. `y` es el centro.
    #[allow(clippy::too_many_arguments)]
    fn recortado(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, w: f32, tam: f32, color: u32) {
        let s: String = s.chars().take(600).map(|c| if c.is_control() { ' ' } else { c }).collect();
        if self.ancho(&s, tam, false) <= w {
            self.rotulo(o, &s, x, y, tam, color, false);
            return;
        }
        let c = self.fuentes.buscar("Carlito", false, false);
        let f = self.fuentes.formar(&c, &s);
        let mut b = f.byte_en(((w - tam * 0.8) / tam).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        let s = format!("{}…", s[..b].trim_end());
        self.rotulo(o, &s, x, y, tam, color, false);
    }
    #[allow(clippy::too_many_arguments)]
    fn boton(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, h: f32, a: Accion, t: &Tema) -> f32 {
        let w = self.ancho(s, TAM, false) + 20.;
        let c = [x, y, w, h];
        if dentro(c, self.raton.0, self.raton.1) {
            o.push(Orden::Rect { x, y, w, h, color: t.encima });
        }
        self.rotulo(o, s, x + 10., y + h / 2., TAM, t.texto, false);
        self.zonas.push((c, a));
        w
    }
    fn aspa(o: &mut Vec<Orden>, x: f32, y: f32, r: f32, color: u32) {
        for s in [1., -1.] {
            o.push(Orden::Linea { x0: x - r, y0: y - r * s, x1: x + r, y1: y + r * s, grosor: 1.3, color, patron: dibujo::Patron::Continuo });
        }
    }

    fn arriba(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        o.push(Orden::Rect { x: 0., y: 0., w: aw, h: ALTO_PEST, color: t.fondo });
        o.push(Orden::Rect { x: 0., y: ALTO_PEST, w: aw, h: ALTO_BARRA, color: t.barra });
        let n = self.pestanas.len().max(1) as f32;
        let w = ((aw - 8.) / n).min(230.);
        for i in 0..self.pestanas.len() {
            let x = 4. + i as f32 * w;
            let c = [x, 4., w - 2., ALTO_PEST - 4.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            if i == self.actual || encima {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if i == self.actual { t.barra } else { t.encima } });
            }
            if i == self.actual {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: 2., color: t.acento });
            }
            self.zonas.push((c, Accion::Pestana(i)));
            let s = self.pestanas[i].titulo.clone();
            let cierre = w > 70.;
            self.recortado(o, &s, x + 10., 4. + c[3] / 2., w - if cierre { 40. } else { 14. }, TAM, t.texto);
            if cierre {
                let q = [x + w - 26., 9., 20., 20.];
                if dentro(q, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
                }
                Self::aspa(o, q[0] + 10., q[1] + 10., 4., t.tenue);
                self.zonas.push((q, Accion::Cerrar(i)));
            }
        }
        let y = ALTO_PEST + 4.;
        let h = ALTO_BARRA - 8.;
        let mut x = 6.;
        x += self.boton(o, "Abrir", x, y, h, Accion::Abrir, t) + 2.;
        if let Some(p) = self.pestanas.get(self.actual) {
            let (conv, nota) = (p.conversion.is_some(), p.nota.clone());
            if matches!(p.vista, Vista::Hoja(_) | Vista::Word(_)) {
                x += self.boton(o, "Buscar", x, y, h, Accion::Buscar, t) + 2.;
            }
            if conv {
                x += self.boton(o, "Cancelar conversión", x, y, h, Accion::Cancelar, t) + 8.;
                self.rotulo(o, "Convirtiendo con LibreOffice…", x, y + h / 2., TAM, t.tenue, false);
            } else {
                x += self.boton(o, "Ver con LibreOffice", x, y, h, Accion::Libreoffice, t) + 8.;
                if let Some(s) = nota {
                    self.recortado(o, &s, x, y + h / 2., (aw - x - 130.).max(0.), TAM, t.tenue);
                }
            }
        }
        let s = if self.oscuro { "Tema claro" } else { "Tema oscuro" };
        let w = self.ancho(s, TAM, false) + 20.;
        if aw - w - 6. > x {
            self.boton(o, s, aw - w - 6., y, h, Accion::Tema, t);
        }
        o.push(Orden::Rect { x: 0., y: ALTO_PEST + ALTO_BARRA - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
    }

    fn formula(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        let y = ALTO_PEST + ALTO_BARRA;
        o.push(Orden::Rect { x: 0., y, w: aw, h: ALTO_FORMULA, color: t.campo });
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let (Some(h), Some((r, (f, c)))) = (v.hoja(), v.seleccion()) else { return };
        let uno = r.f0 == r.f1 && r.c0 == r.c1 || h.combinada(f, c) == Some(r);
        let (f, c) = h.combinada(f, c).map_or((f, c), |m| (m.f0, m.c0));
        let nombre = if uno {
            format!("{}{}", hoja::letras(c), f + 1)
        } else if r.f1 - r.f0 == hoja::MAX_FILAS - 1 && r.c1 - r.c0 == hoja::MAX_COLS - 1 {
            "Toda la hoja".into()
        } else if r.f1 - r.f0 == hoja::MAX_FILAS - 1 {
            format!("{}:{}", hoja::letras(r.c0), hoja::letras(r.c1))
        } else if r.c1 - r.c0 == hoja::MAX_COLS - 1 {
            format!("{}:{}", r.f0 + 1, r.f1 + 1)
        } else {
            format!("{}{}:{}{}", hoja::letras(r.c0), r.f0 + 1, hoja::letras(r.c1), r.f1 + 1)
        };
        let s = v.libro.editable(&h, f, c);
        self.recortado(o, &nombre, 10., y + ALTO_FORMULA / 2., 110., TAM, t.texto);
        o.push(Orden::Rect { x: 126., y: y + 4., w: 1. / self.e, h: ALTO_FORMULA - 8., color: t.linea });
        self.recortado(o, &s, 136., y + ALTO_FORMULA / 2., aw - 146., TAM, t.texto);
        o.push(Orden::Rect { x: 0., y: y + ALTO_FORMULA - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
    }

    /// Mensajes cuando no hay documento que enseñar.
    fn centro(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let [x, y, w, h] = self.contenido;
        let (cx, cy) = (x + w / 2., y + h / 2.);
        let (titulo, detalle, ver) = match self.vista() {
            None => ("Abre un Word o un Excel".to_string(), "Pulsa Ctrl+O o arrastra aquí tus archivos".to_string(), false),
            Some(Vista::Cargando) => ("Abriendo…".into(), String::new(), false),
            Some(Vista::Error(e)) => ("No se ha podido abrir".into(), e.clone(), false),
            Some(Vista::Ajena(e)) => ("Sin vista propia".into(), e.clone(), true),
            _ => return,
        };
        self.rotulo(o, &titulo, cx, cy - 20., 22., t.texto, true);
        for (i, l) in detalle.lines().take(5).enumerate() {
            self.rotulo(o, l, cx, cy + 10. + i as f32 * 20., 15., t.tenue, true);
        }
        let (s, a) = if self.pestanas.is_empty() { ("Abrir archivo", Accion::Abrir) } else { ("Ver con LibreOffice", Accion::Libreoffice) };
        if ver || self.pestanas.is_empty() {
            let w = self.ancho(s, TAM, false) + 20.;
            o.extend(dibujo::marco(cx - w / 2., cy + 34., w, 30., 1., t.linea));
            self.boton(o, s, cx - w / 2., cy + 34., 30., a, t);
        }
    }

    fn barra(&self, vertical: bool) -> Option<(f64, f64, f64)> {
        match self.vista()? {
            Vista::Hoja(v) => Some(v.barra(vertical)),
            Vista::Word(v) => Some(v.barra(vertical)),
            _ => None,
        }
    }
    /// Tirador de la barra: carril, inicio y largo.
    fn tirador(&self, vertical: bool) -> Option<(Caja, f32, f32)> {
        let (p, v, t) = self.barra(vertical)?;
        if t <= v + 0.5 {
            return None;
        }
        let [x, y, w, h] = self.contenido;
        let c = if vertical { [x + w, y, ANCHO_DESP, h] } else { [x, y + h, w, ANCHO_DESP] };
        let largo = if vertical { h } else { w };
        let g = ((v / t) as f32 * largo).max(28.).min(largo);
        Some((c, (p / (t - v)) as f32 * (largo - g), g))
    }
    fn barras(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let [x, y, w, h] = self.contenido;
        if self.barra(true).is_none() {
            return;
        }
        o.push(Orden::Rect { x: x + w, y, w: ANCHO_DESP, h: h + ANCHO_DESP, color: t.barra });
        o.push(Orden::Rect { x, y: y + h, w, h: ANCHO_DESP, color: t.barra });
        for v in [true, false] {
            let Some((c, p, g)) = self.tirador(v) else { continue };
            let activo = dentro(c, self.raton.0, self.raton.1) || matches!(self.arrastre, Arrastre::Barra { vertical, .. } if vertical == v);
            let color = if activo { t.tenue } else { t.tirador };
            o.push(if v {
                Orden::Rect { x: c[0] + 3., y: c[1] + p, w: ANCHO_DESP - 6., h: g, color }
            } else {
                Orden::Rect { x: c[0] + p, y: c[1] + 3., w: g, h: ANCHO_DESP - 6., color }
            });
            self.zonas.push((c, Accion::Barra(v)));
        }
    }

    fn pie(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let y = ah - ALTO_PIE;
        let m = y + ALTO_PIE / 2.;
        o.push(Orden::Rect { x: 0., y, w: aw, h: ALTO_PIE, color: t.barra });
        o.push(Orden::Rect { x: 0., y, w: aw, h: 1. / self.e, color: t.linea });
        let mut der = aw - 6.;
        let zoom = match self.vista() {
            Some(Vista::Hoja(v)) => Some(v.zoom()),
            Some(Vista::Word(v)) => Some(v.zoom),
            _ => None,
        };
        if let Some(z) = zoom {
            for (s, a) in [("+".to_string(), Accion::Zoom(1)), (format!("{} %", (z * 100.).round()), Accion::Zoom(0)), ("−".into(), Accion::Zoom(-1))] {
                der -= self.ancho(&s, TAM, false) + 20.;
                self.boton(o, &s, der, y + 1., ALTO_PIE - 2., a, t);
            }
            if matches!(self.vista(), Some(Vista::Word(_))) {
                der -= self.ancho("Ajustar", TAM, false) + 20.;
                self.boton(o, "Ajustar", der, y + 1., ALTO_PIE - 2., Accion::Ajustar, t);
            }
        }
        let Some(p) = self.pestanas.get(self.actual) else { return };
        if p.leyendo && !matches!(p.vista, Vista::Cargando) {
            let w = self.ancho("Leyendo…", TAM, false) + 14.;
            der -= w;
            self.rotulo(o, "Leyendo…", der, m, TAM, t.tenue, false);
        }
        let n = self.pestanas[self.actual].avisos.len();
        if n > 0 {
            let s = if n == 1 { "Aviso: 1".to_string() } else { format!("Avisos: {n}") };
            der -= self.ancho(&s, TAM, false) + 20.;
            let c = [der, y + 1., aw, ALTO_PIE - 2.];
            o.push(Orden::Rect { x: c[0], y: c[1] + 3., w: self.ancho(&s, TAM, false) + 20., h: c[3] - 6., color: t.aviso });
            let w = self.boton(o, &s, der, y + 1., ALTO_PIE - 2., Accion::Avisos, t);
            debug_assert!(w > 0.);
        }
        der -= 10.;
        let word = match self.vista() {
            Some(Vista::Word(v)) => Some(format!("Página {} de {}", v.pagina_actual() + 1, v.paginas.len())),
            _ => None,
        };
        if let Some(s) = word {
            let s = if self.pestanas[self.actual].leyendo { "Preparando páginas…".into() } else { s };
            self.rotulo(o, &s, 12., m, TAM, t.texto, false);
            return;
        }
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        if let Some((r, _)) = v.seleccion() {
            let k = (self.pestanas[self.actual].id, v.idx, r);
            if self.resumen.as_ref().is_none_or(|x| x.0 != k) {
                let s = v.resumen();
                self.resumen = Some((k, s));
            }
        }
        if let Some(s) = self.resumen.as_ref().and_then(|r| r.1.clone()) {
            let w = self.ancho(&s, TAM, false);
            if w < der * 0.7 {
                der -= w + 10.;
                self.rotulo(o, &s, der, m, TAM, t.texto, false);
            }
        }
        // Pestañas de hojas.
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let idx = v.idx;
        let hojas: Vec<(usize, String, Option<u32>)> =
            v.libro.hojas.iter().enumerate().filter(|h| !h.1.oculta).map(|(i, h)| (i, h.nombre.clone(), h.color_pestana)).collect();
        let anchos: Vec<f32> = hojas.iter().map(|h| (self.ancho(&h.1, TAM, false) + 20.).min(260.)).collect();
        let cabe = |desde: usize, x: f32| {
            let mut x = x;
            (desde..anchos.len()).take_while(|i| {
                x += anchos[*i];
                x <= der
            }).count()
        };
        let mut x = 4.;
        let todas = cabe(0, x) == hojas.len();
        if todas {
            self.primera_hoja = 0;
        } else {
            for (s, d) in [("‹", -1), ("›", 1)] {
                x += self.boton(o, s, x, y + 1., ALTO_PIE - 2., Accion::RuedaHojas(d), t);
            }
            self.primera_hoja = self.primera_hoja.min(hojas.len().saturating_sub(1));
        }
        for (k, (i, n, c)) in hojas.iter().enumerate().skip(self.primera_hoja) {
            let w = anchos[k];
            if x + w > der && k > self.primera_hoja {
                break;
            }
            let caja = [x, y + 1., w.min((der - x).max(20.)), ALTO_PIE - 2.];
            let encima = dentro(caja, self.raton.0, self.raton.1);
            if *i == idx || encima {
                o.push(Orden::Rect { x, y: caja[1], w: caja[2], h: caja[3], color: if *i == idx { t.campo } else { t.encima } });
            }
            if let Some(c) = c.or((*i == idx).then_some(t.acento)) {
                o.push(Orden::Rect { x, y: y + ALTO_PIE - 3., w: caja[2], h: 3., color: c });
            }
            self.recortado(o, n, x + 10., m, caja[2] - 18., TAM, t.texto);
            self.zonas.push((caja, Accion::Hoja(*i)));
            x += w;
        }
    }

    fn cuadro_busqueda(&mut self, o: &mut Vec<Orden>, aw: f32, y: f32, t: &Tema) {
        let w = 380f32.min(aw - 20.);
        let (x, y, h) = (aw - w - 24., y + 8., 38.);
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        let campo = [x + 6., y + 6., w - 190., h - 12.];
        o.push(Orden::Rect { x: campo[0], y: campo[1], w: campo[2], h: campo[3], color: t.campo });
        o.extend(dibujo::marco(campo[0], campo[1], campo[2], campo[3], 1., t.acento));
        let s = self.busca.clone().unwrap_or_default();
        let an = self.ancho(&s, TAM, false);
        o.push(Orden::Recorte { x: campo[0] + 4., y: campo[1], w: campo[2] - 8., h: campo[3] });
        let dx = (an - campo[2] + 14.).max(0.);
        let m = y + h / 2.;
        if s.is_empty() {
            self.rotulo(o, "Buscar", campo[0] + 8., m, TAM, t.tenue, false);
        } else {
            self.rotulo(o, &s, campo[0] + 6. - dx, m, TAM, t.texto, false);
        }
        o.push(Orden::Rect { x: campo[0] + 6. - dx + an, y: campo[1] + 5., w: 1.2, h: campo[3] - 10., color: t.texto });
        o.push(Orden::FinRecorte);
        let (n, c) = match self.vista() {
            Some(Vista::Hoja(v)) => (v.hallazgos.len(), v.cual),
            Some(Vista::Word(v)) => (v.hallazgos.len(), v.cual),
            _ => (0, 0),
        };
        let r = if s.is_empty() { String::new() } else if self.buscando.is_some() { "Buscando…".into() } else if n == 0 { "Sin resultados".into() } else { format!("{} de {n}", c + 1) };
        self.rotulo(o, &r, campo[0] + campo[2] + 8., m, 13., t.tenue, false);
        let mut bx = x + w - 84.;
        for (s, a) in [("‹", Accion::Siguiente(-1)), ("›", Accion::Siguiente(1)), ("×", Accion::CerrarBusqueda)] {
            self.boton(o, s, bx, y + 5., h - 10., a, t);
            bx += 27.;
        }
        // El cuadro tapa lo que hay debajo.
        self.zonas.insert(0, ([x, y, w, h], Accion::Buscar));
    }

    fn lista_avisos(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let mut v: Vec<String> = p.avisos.iter().take(14).cloned().collect();
        if p.avisos.len() > 14 {
            v.push(format!("y {} más", p.avisos.len() - 14));
        }
        let w = 560f32.min(aw - 20.);
        let h = v.len() as f32 * 22. + 16.;
        let (x, y) = (aw - w - 10., ah - ALTO_PIE - h - 6.);
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        for (i, s) in v.iter().enumerate() {
            let mut c = s.chars();
            let s: String = c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default();
            self.recortado(o, &s, x + 12., y + 19. + i as f32 * 22., w - 24., TAM, t.texto);
        }
        self.zonas.push(([x, y, w, h], Accion::Avisos));
    }

    // ---------- Entrada ----------

    fn rebuscar(&mut self) {
        self.num_busca += 1;
        if let Some(b) = self.buscando.take() {
            b.store(true, Relaxed);
        }
        let Some(s) = self.busca.clone() else { return };
        // En una hoja enorme, buscar a cada tecla congelaría la ventana.
        if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            if let Some(h) = v.hoja().filter(|h| !s.is_empty() && h.num_celdas() > 50_000) {
                v.hallazgos.clear();
                let parar = Arc::new(AtomicBool::new(false));
                let (l, em, n, p) = (v.libro.clone(), self.emisor.clone(), self.num_busca, parar.clone());
                let hilo = move || {
                    let r = l.buscar_con(&h, &s, &p);
                    if !p.load(Relaxed) {
                        em(Evento::Hallado(n, r));
                    }
                };
                if std::thread::Builder::new().spawn(hilo).is_ok() {
                    self.buscando = Some(parar);
                }
                return;
            }
        }
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.buscar(&s),
            Some(Vista::Word(v)) => v.buscar(&s),
            _ => {}
        }
    }
    fn cerrar_busqueda(&mut self) {
        self.busca = None;
        self.rebuscar();
        for p in &mut self.pestanas {
            match &mut p.vista {
                Vista::Hoja(v) => v.hallazgos.clear(),
                Vista::Word(v) => v.hallazgos.clear(),
                _ => {}
            }
        }
    }
    fn siguiente(&mut self, d: i32) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.siguiente(d),
            Some(Vista::Word(v)) => v.siguiente(d),
            _ => {}
        }
    }
    fn zoom(&mut self, d: i32) {
        const PASOS: [f32; 14] = [0.25, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
        let nuevo = |z: f32| match d {
            0 => 1.,
            d if d > 0 => PASOS.iter().copied().find(|p| *p > z + 0.01).unwrap_or(4.),
            _ => PASOS.iter().rev().copied().find(|p| *p < z - 0.01).unwrap_or(0.25),
        };
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.poner_zoom(nuevo(v.zoom())),
            Some(Vista::Word(v)) => v.poner_zoom(nuevo(v.zoom)),
            _ => {}
        }
    }
    fn convertir(&mut self) {
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| p.conversion.is_none()) else { return };
        p.nota = None;
        if libreoffice::programa().is_none() {
            p.nota = Some("LibreOffice no está instalado".into());
            return;
        }
        let Some(base) = libreoffice::cache() else { return };
        let c = Arc::new(AtomicBool::new(false));
        p.conversion = Some(c.clone());
        let (id, ruta, em) = (p.id, p.ruta.clone(), self.emisor.clone());
        std::thread::spawn(move || em(Evento::Convertido(id, libreoffice::convertir(&ruta, &base, &c))));
    }

    fn hacer(&mut self, a: Accion) -> Option<Orden2> {
        match a {
            Accion::Pestana(i) => self.elegir(i),
            Accion::Cerrar(i) => self.cerrar(i),
            Accion::Abrir => return Some(Orden2::Dialogo),
            Accion::Buscar => {
                if matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_))) && self.busca.is_none() {
                    self.busca = Some(String::new());
                }
            }
            Accion::Libreoffice => self.convertir(),
            Accion::Cancelar => {
                if let Some(c) = self.pestanas.get(self.actual).and_then(|p| p.conversion.as_ref()) {
                    c.store(true, Relaxed);
                }
            }
            Accion::Tema => {
                self.oscuro = !self.oscuro;
                crate::guardar_tema(self.oscuro);
            }
            Accion::Hoja(i) => {
                if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    v.ir_a_hoja(i);
                }
                self.rebuscar();
            }
            Accion::RuedaHojas(d) => self.primera_hoja = (self.primera_hoja as i32 + d).max(0) as usize,
            Accion::Zoom(d) => self.zoom(d),
            Accion::Ajustar => {
                if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    v.ajustar_ancho();
                }
            }
            Accion::Avisos => self.ver_avisos = !self.ver_avisos,
            Accion::Siguiente(d) => self.siguiente(d),
            Accion::CerrarBusqueda => self.cerrar_busqueda(),
            Accion::Barra(_) => {}
        }
        None
    }
    fn zona(&self, x: f32, y: f32) -> Option<Accion> {
        self.zonas.iter().rev().find(|z| dentro(z.0, x, y)).map(|z| z.1)
    }

    /// Devuelve si hay que volver a dibujar y qué cursor toca.
    pub fn mover(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let antes = self.zona(self.raton.0, self.raton.1);
        self.raton = (x, y);
        let ahora = self.zona(x, y);
        match self.arrastre {
            Arrastre::Seleccion => {
                match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Hoja(v)) => v.arrastrar(x, y),
                    Some(Vista::Word(v)) => v.arrastrar(x, y),
                    _ => {}
                }
                return (true, if matches!(self.vista(), Some(Vista::Word(_))) { Cursor::Texto } else { Cursor::Celda });
            }
            Arrastre::Barra { vertical, agarre } => {
                self.mover_barra(vertical, agarre);
                return (true, Cursor::Flecha);
            }
            Arrastre::No => {}
        }
        let c = if ahora.is_some() || !dentro(self.contenido, x, y) {
            Cursor::Flecha
        } else {
            match self.vista() {
                Some(Vista::Hoja(v)) => if v.enlace_en(x, y).is_some() { Cursor::Mano } else { Cursor::Celda },
                Some(Vista::Word(v)) if v.enlace_en(x, y).is_some() => Cursor::Mano,
                Some(Vista::Word(v)) if v.sobre_texto(x, y) => Cursor::Texto,
                _ => Cursor::Flecha,
            }
        };
        let destino = (c == Cursor::Mano).then(|| self.enlace_en(x, y)).flatten().map(|d| {
            // Sin controles ni marcas de dirección, que pueden disfrazarlo.
            d.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')).take(500).collect::<String>()
        });
        let cambia = destino != self.destino;
        self.destino = destino;
        (antes != ahora || cambia, c)
    }
    fn enlace_en(&self, x: f32, y: f32) -> Option<String> {
        match self.vista()? {
            Vista::Hoja(v) => v.enlace_en(x, y),
            Vista::Word(v) => v.enlace_en(x, y),
            _ => None,
        }
    }
    fn mover_barra(&mut self, vertical: bool, agarre: f32) {
        let (Some((c, _, g)), Some((_, v, t))) = (self.tirador(vertical), self.barra(vertical)) else { return };
        let (p, ini, largo) = if vertical { (self.raton.1, c[1], c[3]) } else { (self.raton.0, c[0], c[2]) };
        let k = ((p - agarre - ini) / (largo - g).max(1.)).clamp(0., 1.) as f64;
        self.ir(vertical, k * (t - v));
    }
    fn ir(&mut self, vertical: bool, p: f64) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.ir(vertical, p),
            Some(Vista::Word(v)) => v.ir(vertical, p),
            _ => {}
        }
    }
    pub fn pulsar(&mut self, x: f32, y: f32, m: Mods, veces: u32) -> Option<Orden2> {
        self.raton = (x, y);
        self.pulsado = (x, y);
        let a = self.zona(x, y);
        if self.ver_avisos && a != Some(Accion::Avisos) {
            self.ver_avisos = false;
        }
        if let Some(Accion::Barra(vertical)) = a {
            if let Some((c, p, g)) = self.tirador(vertical) {
                let q = if vertical { y - c[1] } else { x - c[0] };
                let agarre = if q >= p && q <= p + g { q - p } else { g / 2. };
                self.arrastre = Arrastre::Barra { vertical, agarre };
                self.mover_barra(vertical, agarre);
            }
            return None;
        }
        if let Some(a) = a {
            return self.hacer(a);
        }
        if dentro(self.contenido, x, y) {
            match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                Some(Vista::Hoja(v)) => v.pulsar(x, y, m.mayus),
                Some(Vista::Word(v)) => v.pulsar(x, y, m.mayus, veces),
                _ => return None,
            }
            self.arrastre = Arrastre::Seleccion;
        }
        None
    }
    pub fn soltar(&mut self, x: f32, y: f32) -> Option<Orden2> {
        let a = std::mem::replace(&mut self.arrastre, Arrastre::No);
        let quieto = (x - self.pulsado.0).abs() < 4. && (y - self.pulsado.1).abs() < 4.;
        if a != Arrastre::Seleccion || !quieto {
            return None;
        }
        let d = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => {
                let d = v.enlace_en(x, y)?;
                if d.starts_with('#') {
                    v.ir_a_referencia(&d);
                    return None;
                }
                d
            }
            Some(Vista::Word(v)) if !v.hay_seleccion() => v.enlace_en(x, y)?,
            _ => return None,
        };
        // Solo web y correo: nunca archivos ni programas.
        if ooxml::enlace_seguro(&d) {
            return Some(Orden2::Fuera(d));
        }
        self.pestanas[self.actual].nota = Some("Este enlace no se abre por seguridad".into());
        None
    }
    pub fn pulsar_medio(&mut self, x: f32, y: f32) {
        if let Some(Accion::Pestana(i) | Accion::Cerrar(i)) = self.zona(x, y) {
            self.cerrar(i);
        }
    }
    pub fn rueda(&mut self, dx: f64, dy: f64, m: Mods) {
        if m.ctrl {
            if dy != 0. {
                self.zoom(if dy < 0. { 1 } else { -1 });
            }
            return;
        }
        let (dx, dy) = if m.mayus && dx == 0. { (dy, 0.) } else { (dx, dy) };
        if self.raton.1 < ALTO_PEST && self.pestanas.len() > 1 {
            return;
        }
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.desplazar(dx, dy),
            Some(Vista::Word(v)) => v.desplazar(dx, dy),
            _ => {}
        }
        let (x, y) = self.raton;
        self.mover(x, y);
    }
    pub fn pegar(&mut self, s: &str) {
        if let Some(b) = &mut self.busca {
            b.extend(s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500));
            self.rebuscar();
        }
    }

    pub fn tecla(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        if k == Tecla::F5 {
            self.recargar();
            return None;
        }
        if m.ctrl {
            match k {
                Tecla::Letra('o') => return Some(Orden2::Dialogo),
                Tecla::Letra('q') => return Some(Orden2::Salir),
                Tecla::Letra('w') => {
                    if self.pestanas.is_empty() {
                        return Some(Orden2::Salir);
                    }
                    self.cerrar(self.actual);
                }
                Tecla::Letra('f') => return self.hacer(Accion::Buscar),
                Tecla::Letra('v') if self.busca.is_some() => return Some(Orden2::Pegar),
                Tecla::Letra('+' | '=') => self.zoom(1),
                Tecla::Letra('-') => self.zoom(-1),
                Tecla::Letra('0') => self.zoom(0),
                Tecla::Tab if !self.pestanas.is_empty() => {
                    let n = self.pestanas.len();
                    self.elegir((self.actual + if m.mayus { n - 1 } else { 1 }) % n);
                }
                Tecla::Letra('c') => {
                    let s = match self.vista() {
                        Some(Vista::Hoja(v)) => v.copiar(),
                        Some(Vista::Word(v)) => v.copiar(),
                        _ => String::new(),
                    };
                    return (!s.is_empty()).then_some(Orden2::Copiar(s));
                }
                Tecla::Letra('a') if self.busca.is_none() => match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Hoja(v)) => v.todo(),
                    Some(Vista::Word(v)) => v.todo(),
                    _ => {}
                },
                _ => self.tecla_vista(k, m),
            }
            return None;
        }
        if let Some(b) = &mut self.busca {
            match k {
                Tecla::Esc => self.cerrar_busqueda(),
                Tecla::Intro | Tecla::F3 => self.siguiente(if m.mayus { -1 } else { 1 }),
                Tecla::Borrar => {
                    b.pop();
                    self.rebuscar();
                }
                Tecla::Letra(_) if !m.alt => {
                    b.extend(texto.unwrap_or("").chars().filter(|c| !c.is_control()));
                    self.rebuscar();
                }
                Tecla::Arr | Tecla::Aba | Tecla::RePag | Tecla::AvPag => self.tecla_vista(k, m),
                _ => {}
            }
            return None;
        }
        if k == Tecla::Esc {
            self.ver_avisos = false;
        }
        self.tecla_vista(k, m);
        None
    }
    fn tecla_vista(&mut self, k: Tecla, m: Mods) {
        let mut otra_hoja = false;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) if !v.libro.hojas.is_empty() => match k {
                Tecla::Izq => v.mover(0, -1, m.mayus, m.ctrl),
                Tecla::Der => v.mover(0, 1, m.mayus, m.ctrl),
                Tecla::Arr => v.mover(-1, 0, m.mayus, m.ctrl),
                Tecla::Aba => v.mover(1, 0, m.mayus, m.ctrl),
                Tecla::Intro => v.mover(if m.mayus { -1 } else { 1 }, 0, false, false),
                Tecla::Tab => v.mover(0, if m.mayus { -1 } else { 1 }, false, false),
                Tecla::RePag | Tecla::AvPag if m.ctrl => {
                    v.hoja_vecina(if k == Tecla::AvPag { 1 } else { -1 });
                    otra_hoja = true;
                }
                Tecla::RePag => v.pagina(-1, m.mayus),
                Tecla::AvPag => v.pagina(1, m.mayus),
                Tecla::Inicio => v.inicio(m.ctrl, m.mayus),
                Tecla::Fin if m.ctrl => v.fin(m.mayus),
                _ => {}
            },
            Some(Vista::Word(v)) => match k {
                Tecla::Arr => v.desplazar(0., -50.),
                Tecla::Aba => v.desplazar(0., 50.),
                Tecla::Izq => v.desplazar(-50., 0.),
                Tecla::Der => v.desplazar(50., 0.),
                Tecla::RePag => v.pantalla(-1.),
                Tecla::AvPag => v.pantalla(1.),
                Tecla::Letra(' ') => v.pantalla(if m.mayus { -1. } else { 1. }),
                Tecla::Inicio => v.ir_a_pagina(0),
                Tecla::Fin => v.ir(true, f64::MAX),
                _ => {}
            },
            _ => {}
        }
        if otra_hoja {
            self.rebuscar();
        }
    }
    /// Solo para capturas y pruebas.
    pub fn preparar(&mut self, hoja: Option<usize>, zoom: Option<f32>, baja: f64, buscar: Option<&str>) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => {
                if let Some(h) = hoja {
                    v.ir_a_hoja(h);
                }
                if let Some(z) = zoom {
                    v.poner_zoom(z);
                }
                v.desplazar(0., baja);
            }
            Some(Vista::Word(v)) => {
                if let Some(z) = zoom {
                    v.poner_zoom(z);
                }
                if let Some(h) = hoja {
                    v.ir_a_pagina(h);
                }
                v.desplazar(0., baja);
            }
            _ => {}
        }
        if let Some(b) = buscar {
            self.busca = Some(b.into());
            self.rebuscar();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Mutex;

    struct Banco {
        app: App,
        rx: Receiver<Evento>,
        px: Vec<u32>,
    }
    impl Banco {
        fn nuevo() -> Banco {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            Banco { app: App::nueva(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false), rx, px: vec![0; 900 * 600] }
        }
        fn abrir(&mut self, nombre: &str, datos: &[u8]) {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("oficina-ui-{}-{}-{nombre}", std::process::id(), N.fetch_add(1, Relaxed)));
            std::fs::write(&p, datos).unwrap();
            self.app.abrir(p.clone());
            self.esperar();
            std::fs::remove_file(p).unwrap();
        }
        fn esperar(&mut self) {
            while self.app.leyendo() {
                let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
                self.app.evento(e);
            }
            self.pintar();
        }
        fn pintar(&mut self) {
            self.app.pintar(&mut self.px, 900, 600, 1.);
        }
        fn clic(&mut self, x: f32, y: f32) -> Option<Orden2> {
            self.pintar();
            self.app.mover(x, y);
            let a = self.app.pulsar(x, y, Mods::default(), 1);
            let b = self.app.soltar(x, y);
            self.pintar();
            a.or(b)
        }
        fn accion(&mut self, a: Accion) -> Option<Orden2> {
            self.pintar();
            let c = self.app.zonas.iter().find(|z| z.1 == a).unwrap_or_else(|| panic!("{a:?} no está en pantalla")).0;
            self.clic(c[0] + c[2] / 2., c[1] + c[3] / 2.)
        }
        fn tecla(&mut self, k: Tecla, ctrl: bool) -> Option<Orden2> {
            let t = if let Tecla::Letra(c) = k { c.to_string() } else { String::new() };
            let r = self.app.tecla(k, Mods { ctrl, ..Default::default() }, Some(&t));
            self.pintar();
            r
        }
    }
    const CTRL_C: (Tecla, bool) = (Tecla::Letra('c'), true);

    #[test]
    fn hoja_teclado_busqueda_y_copia() {
        let mut b = Banco::nuevo();
        b.abrir("a.csv", "nombre;total\nuno;1,5\ndos;2\n\"con \"\"tab\"\"\";3\n".as_bytes());
        b.tecla(Tecla::Letra('a'), true);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("nombre\ttotal\nuno\t1,5\ndos\t2\n\"con \"\"tab\"\"\"\t3\n".into())));
        b.tecla(Tecla::Inicio, true);
        b.tecla(Tecla::Aba, true);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("con \"tab\"".into())));
        b.tecla(Tecla::Letra('f'), true);
        for c in "DOS".chars() {
            b.tecla(Tecla::Letra(c), false);
        }
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("dos".into())));
        b.tecla(Tecla::Esc, false);
        // Columna entera desde su cabecera.
        let Some(Vista::Hoja(v)) = b.app.vista() else { panic!() };
        let x = v.seleccion().map(|_| 34.5 + 64. + 20.).unwrap();
        b.clic(x, ALTO_PEST + ALTO_BARRA + ALTO_FORMULA + 8.);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("total\n1,5\n2\n3\n".into())));
    }
    #[test]
    fn pestanas_y_errores() {
        let mut b = Banco::nuevo();
        assert_eq!(b.accion(Accion::Abrir), Some(Orden2::Dialogo));
        b.abrir("a.docx", b"PK\x03\x04roto");
        assert!(matches!(b.app.vista(), Some(Vista::Error(_))));
        b.abrir("b.csv", b"a;b\n");
        b.abrir("c.pptx", b"x");
        assert!(matches!(b.app.vista(), Some(Vista::Ajena(_))));
        b.abrir("d.zzz", b"x");
        b.app.abrir("/no/existe.xlsx".into());
        b.esperar();
        let Some(Vista::Error(e)) = b.app.vista() else { panic!() };
        assert!(e.contains("no existe"));
        assert_eq!(b.app.pestanas.len(), 5);
        b.accion(Accion::Pestana(1));
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))));
        b.accion(Accion::Cerrar(0));
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))), "sigue en la misma pestaña");
        for _ in 0..4 {
            assert_eq!(b.tecla(Tecla::Letra('w'), true), None);
        }
        assert_eq!(b.tecla(Tecla::Letra('w'), true), Some(Orden2::Salir));
    }
    #[test]
    fn enlaces_solo_web_y_correo() {
        let mut f = Fuentes::default();
        let cara = f.buscar("Carlito", false, false);
        for (d, va) in [("https://example.com/a", true), ("mailto:a@b.c", true), ("file:///etc/passwd", false), ("javascript:alert(1)", false), ("../otro.docx", false), ("HTTP://x", true)] {
            let mut b = Banco::nuevo();
            b.abrir("a.csv", b"x");
            let texto = maquetacion::TextoPag { x: 0., y: 0., w: 300., h: 300., tam: 10., forma: f.formar(&cara, "x"), tras: maquetacion::Tras::Parrafo };
            let p = Pagina { ancho: 300., alto: 300., textos: vec![texto], enlaces: vec![maquetacion::EnlacePag { caja: [0., 0., 300., 300.], destino: d.into() }], ..Default::default() };
            b.app.pestanas[0].vista = Vista::Word(Box::new(VistaWord::nueva(vec![p])));
            b.pintar();
            b.app.mover(440., 200.);
            assert_eq!(b.app.destino.as_deref(), Some(d));
            let r = b.clic(440., 200.);
            assert_eq!(r, va.then(|| Orden2::Fuera(d.into())), "{d}");
            assert_eq!(b.app.pestanas[0].nota.is_some(), !va);
        }
    }
    #[test]
    fn recarga_y_busqueda_en_otro_hilo() {
        let mut b = Banco::nuevo();
        let p = std::env::temp_dir().join(format!("oficina-ui-recarga-{}.csv", std::process::id()));
        std::fs::write(&p, "viejo\n").unwrap();
        b.app.abrir(p.clone());
        b.esperar();
        b.app.comprobar();
        assert!(!b.app.leyendo(), "sin cambios no se relee");
        std::fs::write(&p, format!("nuevo\n{}aguja\n", "x\n".repeat(60_000))).unwrap();
        b.app.abrir(p.clone());
        assert!(b.app.leyendo() && b.app.pestanas.len() == 1);
        b.esperar();
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("nuevo".into())));
        b.tecla(Tecla::Letra('f'), true);
        for c in "aguja".chars() {
            b.tecla(Tecla::Letra(c), false);
        }
        assert!(b.app.buscando.is_some());
        b.esperar();
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("aguja".into())));
        // Si deja de poder leerse se conserva lo que había.
        std::fs::remove_file(&p).unwrap();
        b.tecla(Tecla::F5, false);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))) && b.app.pestanas[0].nota.is_some());
    }
    #[test]
    fn barra_y_tamanos_minimos() {
        let mut b = Banco::nuevo();
        b.abrir("a.csv", "x\n".repeat(5000).as_bytes());
        let c = b.app.zonas.iter().find(|z| z.1 == Accion::Barra(true)).unwrap().0;
        b.app.pulsar(c[0] + 5., c[1] + 2., Mods::default(), 1);
        b.app.mover(c[0] + 5., 9999.);
        let (p, v, t) = b.app.barra(true).unwrap();
        assert!((p + v - t).abs() < 1.);
        b.app.soltar(0., 0.);
        for (w, h) in [(1, 1), (40, 900), (900, 40), (200, 200)] {
            let mut px = vec![0; w * h];
            b.app.ver_avisos = true;
            b.app.busca = Some("x".into());
            b.app.pintar(&mut px, w, h, 2.);
        }
    }
}
