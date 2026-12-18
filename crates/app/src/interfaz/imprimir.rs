//! Print dialog (CUPS, with preview) and export-to-PDF dialog with options.
use super::compaginar::{self, Contenido};
use super::esquema::Esquema;
use super::imprenta::{Caras, Envio, Impresoras, Papel, Programas};
use super::papel::{Destino, Eleccion, Hecho, Marcas, Origen, Trabajo};
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{channel, Sender};

const FILA: f32 = 32.;
const ETIQUETA: f32 = 116.;
const IZQ: f32 = 520.;
/// Side of each thumbnail, in logical pixels.
const LADO: f32 = 150.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Modo {
    Imprimir,
    Pdf,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Clase {
    Texto,
    Hoja,
    Laminas,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fila {
    Impresora,
    Copias,
    Que,
    Contenido,
    Paginas,
    Caras,
    Orientacion,
    Papel,
    PorHoja,
    Imagenes,
    Resolucion,
    Marcadores,
    Enlaces,
    Comentarios,
    Titulo,
    Autor,
    Asunto,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Alcance {
    Todas,
    Actual,
    Seleccion,
    Intervalo,
}
/// What is clicked in the dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pulsa {
    /// Row and option.
    Opcion(u8, u8),
    Marcar(u8),
    /// Row and step (printer or copies).
    Paso(u8, i8),
    Intercaladas,
    Aceptar,
    Visor,
    Cancelar,
    /// Inside the dialog, nothing else.
    Nada,
}
/// What arrives from other threads.
pub enum Aviso {
    Impresoras(u64, Impresoras),
    /// Workbook pages for the preview, with each sheet's first page.
    Paginas(u64, Arc<Vec<Pagina>>, Vec<(String, usize)>),
    Esquema(u64, Esquema),
    Miniatura(u64, usize, (u32, u32), Arc<Vec<u8>>),
    Impreso(u64, Result<Hecho, String>),
}

/// Image qualities offered.
const CALIDADES: [Option<u8>; 5] = [None, Some(95), Some(85), Some(75), Some(50)];

/// What the thumbnail thread sees.
struct Plan {
    gen: u64,
    fuente: Arc<Vec<Pagina>>,
    notas: Arc<Vec<String>>,
    elegidas: Vec<usize>,
    contenido: Contenido,
    por_hoja: u8,
    hoja: (f32, f32),
}
struct Pedido {
    plan: Arc<Plan>,
    hoja: usize,
    px: (u32, u32),
}

pub(super) struct Dialogo {
    modo: Modo,
    clase: Clase,
    pestana: u64,
    sello: u64,
    filas: Vec<Fila>,
    foco: usize,
    impresoras: Option<Impresoras>,
    impresora: usize,
    copias: u32,
    copias_tecleadas: bool,
    intercaladas: bool,
    /// Spreadsheets: active sheet, selection or whole workbook.
    que: u8,
    contenido: Contenido,
    alcances: Vec<Alcance>,
    alcance: Alcance,
    intervalo: Campo,
    caras: Caras,
    apaisado: bool,
    natural: bool,
    papel: Papel,
    por_hoja: u8,
    calidad: usize,
    ppp: u32,
    marcadores: bool,
    enlaces: bool,
    comentarios: bool,
    titulo: Campo,
    autor: Campo,
    asunto: Campo,
    // Document data.
    fuente: Option<Arc<Vec<Pagina>>>,
    hojas: Vec<(String, usize)>,
    notas: Arc<Vec<String>>,
    actual: usize,
    elegidas_doc: Option<(usize, usize)>,
    libro: Option<(Libro, bool, usize, Option<::hoja::Rango>)>,
    pide_paginas: u64,
    esquema: Option<Esquema>,
    error: Option<String>,
    // Preview.
    plan: Option<Arc<Plan>>,
    gen: u64,
    vigente: Arc<AtomicU64>,
    trabajador: Option<Sender<Pedido>>,
    hechas: HashMap<usize, ((u32, u32), Arc<Vec<u8>>)>,
    pedidas: HashSet<(usize, (u32, u32))>,
    desde: f32,
    alto_previa: f32,
}
/// Dialog state and what is remembered between uses.
#[derive(Default)]
pub(super) struct Estado {
    pub dialogo: Option<Box<Dialogo>>,
    /// PDF job already chosen, waiting for the file name.
    pub pendiente: Option<(u64, Trabajo)>,
    sig: u64,
    recuerdo: Option<(usize, u32, bool, bool, bool)>,
    /// Where to look for `lp` and `lpstat` (tests swap them).
    pub programas: Programas,
}

impl Dialogo {
    fn campo(&mut self, k: u8) -> Option<&mut Campo> {
        match k {
            0 => Some(&mut self.intervalo),
            1 => Some(&mut self.titulo),
            2 => Some(&mut self.autor),
            3 => Some(&mut self.asunto),
            _ => None,
        }
    }
    fn campo_de(f: Fila) -> Option<u8> {
        match f {
            Fila::Paginas => Some(0),
            Fila::Titulo => Some(1),
            Fila::Autor => Some(2),
            Fila::Asunto => Some(3),
            _ => None,
        }
    }
    fn fila(&self) -> Fila {
        self.filas[self.foco.min(self.filas.len() - 1)]
    }
    fn nombre_alcance(&self, a: Alcance) -> &'static str {
        match (a, self.clase) {
            (Alcance::Todas, _) => "Todas",
            (Alcance::Actual, Clase::Laminas) => "La que se ve",
            (Alcance::Actual, _) => "La actual",
            (Alcance::Seleccion, _) => "Lo elegido",
            (Alcance::Intervalo, _) => "Estas:",
        }
    }
    /// Options of a pick-one row, and the chosen one.
    fn opciones(&self, f: Fila) -> Option<(Vec<String>, usize)> {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Some(match f {
            Fila::Que => (v(&["Hoja activa", "Selección", "Todo el libro"]), self.que as usize),
            Fila::Contenido => (
                v(&["Diapositivas", "Con notas", "3 por página", "6 por página"]),
                match self.contenido {
                    Contenido::Paginas => 0,
                    Contenido::Notas => 1,
                    Contenido::Folleto(3) => 2,
                    Contenido::Folleto(_) => 3,
                },
            ),
            Fila::Paginas => (self.alcances.iter().map(|a| self.nombre_alcance(*a).to_string()).collect(), self.alcances.iter().position(|a| *a == self.alcance).unwrap_or(0)),
            Fila::Caras => (v(&["Una cara", "Doble: borde largo", "Doble: borde corto"]), self.caras as usize),
            Fila::Orientacion => (v(&[crate::idioma::trc("papel", "Vertical"), crate::idioma::trc("papel", "Horizontal")]), self.apaisado as usize),
            Fila::Papel => (Papel::TODOS.iter().map(|p| p.nombre().to_string()).collect(), Papel::TODOS.iter().position(|p| *p == self.papel).unwrap_or(0)),
            Fila::PorHoja => (v(&["1", "2", "4"]), [1, 2, 4].iter().position(|n| *n == self.por_hoja).unwrap_or(0)),
            Fila::Imagenes => (CALIDADES.iter().map(|c| c.map_or("Sin pérdidas".into(), |q| format!("JPEG {q} %"))).collect(), self.calidad),
            Fila::Resolucion => (v(&["300 ppp", "150 ppp"]), (self.ppp == 150) as usize),
            _ => return None,
        })
    }
    /// Sets an option. True if it changes what gets printed.
    fn poner(&mut self, f: Fila, i: usize) -> bool {
        let Some((v, _)) = self.opciones(f) else { return false };
        let i = i.min(v.len() - 1);
        match f {
            Fila::Que => self.que = i as u8,
            Fila::Contenido => {
                self.contenido = [Contenido::Paginas, Contenido::Notas, Contenido::Folleto(3), Contenido::Folleto(6)][i];
                // Notes pages and handouts are portrait A4; slides are landscape.
                self.apaisado = i == 0;
            }
            Fila::Paginas => self.alcance = self.alcances[i],
            Fila::Caras => self.caras = [Caras::Una, Caras::Largo, Caras::Corto][i],
            Fila::Orientacion => self.apaisado = i == 1,
            Fila::Papel => self.papel = Papel::TODOS[i],
            Fila::PorHoja => self.por_hoja = [1, 2, 4][i],
            Fila::Imagenes => self.calidad = i,
            Fila::Resolucion => self.ppp = if i == 1 { 150 } else { 300 },
            _ => {}
        }
        !matches!(f, Fila::Caras | Fila::Imagenes | Fila::Resolucion)
    }
    fn marca(&mut self, f: Fila) -> Option<&mut bool> {
        match f {
            Fila::Marcadores => Some(&mut self.marcadores),
            Fila::Enlaces => Some(&mut self.enlaces),
            Fila::Comentarios => Some(&mut self.comentarios),
            _ => None,
        }
    }
    fn total_origen(&self) -> Option<usize> {
        self.fuente.as_ref().map(|f| f.len())
    }
    /// Source pages that come out, or why it is not known.
    fn elegidas(&self) -> Result<Vec<usize>, String> {
        let n = self.total_origen().ok_or("")?;
        match self.alcance {
            Alcance::Todas => Ok((0..n).collect()),
            Alcance::Actual => Ok(vec![self.actual.min(n.saturating_sub(1))]),
            Alcance::Seleccion => Ok(self.elegidas_doc.map_or(vec![], |(a, b)| (a..=b.min(n.saturating_sub(1))).collect())),
            Alcance::Intervalo => compaginar::intervalo(&self.intervalo.texto, n),
        }
    }
    /// Paper sheet as seen: turned when two pages go on it.
    fn hoja(&self) -> (f32, f32) {
        let (w, h) = self.papel.medidas();
        let (w, h) = if self.apaisado { (h, w) } else { (w, h) };
        if self.por_hoja == 2 {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// Rebuilds what the preview shows after an option changes.
    fn rehacer(&mut self) {
        self.error = None;
        self.gen += 1;
        self.vigente.store(self.gen, Relaxed);
        self.hechas.clear();
        self.pedidas.clear();
        self.plan = None;
        let Some(fuente) = self.fuente.clone() else { return };
        match self.elegidas() {
            Ok(elegidas) => {
                self.plan = Some(Arc::new(Plan { gen: self.gen, fuente, notas: self.notas.clone(), elegidas, contenido: self.contenido, por_hoja: self.por_hoja, hoja: self.hoja() }));
            }
            Err(e) => self.error = Some(e),
        }
        self.desde = self.desde.min(self.alto_previa);
    }
    fn hojas_papel(&self) -> usize {
        self.plan.as_ref().map_or(0, |p| p.contenido.cuantas(p.elegidas.len()).div_ceil(p.por_hoja.max(1) as usize))
    }
}

/// Paints one paper sheet with its pages, in the thumbnail thread.
fn miniatura(p: &Plan, hoja: usize, (w, h): (u32, u32), pintor: &mut Pintor, f: &mut Fuentes) -> Option<Vec<u8>> {
    let mut px = vec![0xFFFFFFu32; w as usize * h as usize];
    let mut l = Lienzo::nuevo(&mut px, w as usize, h as usize);
    let n = p.por_hoja.max(1) as usize;
    for (j, c) in compaginar::reparto(p.por_hoja).iter().enumerate() {
        let i = hoja * n + j;
        let Some(pag) = compaginar::salida(&p.fuente, &p.notas, &p.elegidas, p.contenido, i, f) else { break };
        // A small margin, like the printer leaves.
        let caja = [c[0] * w as f32, c[1] * h as f32, c[2] * w as f32, c[3] * h as f32];
        let m = caja[2].min(caja[3]) * 0.03;
        let (k, x, y) = compaginar::encajar((pag.ancho, pag.alto), [caja[0] + m, caja[1] + m, caja[2] - 2. * m, caja[3] - 2. * m]);
        l.meter_recorte(x, y, pag.ancho * k, pag.alto * k);
        pintor.pintar(&mut l, &pag.ordenes, k, x, y);
        l.sacar_recorte();
        if n > 1 {
            l.linea((x, y), (x + pag.ancho * k, y), 1., 0xD0D0D0, dibujo::Patron::Continuo);
        }
    }
    let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut b = vec![];
    let e = image::codecs::png::PngEncoder::new_with_quality(&mut b, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter);
    image::ImageEncoder::write_image(e, &rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(b)
}

/// Thread that paints the requested thumbnails, skipping those no longer shown.
fn trabajador(em: Emisor, vigente: Arc<AtomicU64>) -> Option<Sender<Pedido>> {
    let (tx, rx) = channel::<Pedido>();
    let hilo = move || {
        let (mut pintor, mut f) = (Pintor::default(), Fuentes::default());
        while let Ok(p) = rx.recv() {
            let mut cola = vec![p];
            cola.extend(rx.try_iter());
            for p in cola {
                if p.plan.gen != vigente.load(Relaxed) {
                    continue;
                }
                let r = catch_unwind(AssertUnwindSafe(|| miniatura(&p.plan, p.hoja, p.px, &mut pintor, &mut f)));
                if let Ok(Some(b)) = r {
                    em(Evento::Imprenta(Aviso::Miniatura(p.plan.gen, p.hoja, p.px, Arc::new(b))));
                }
            }
        }
    };
    std::thread::Builder::new().name("miniaturas".into()).spawn(hilo).ok()?;
    Some(tx)
}

impl App {
    pub(super) fn abrir_imprimir(&mut self, modo: Modo) {
        let Some(p) = self.pestanas.get_mut(self.actual) else { return };
        if p.leyendo {
            self.anotar("Espera a que termine de leerse");
            return;
        }
        let (clase, fuente, notas, actual, elegidas_doc, libro) = match &mut p.vista {
            // Slides being edited are drawn now (they are cached), with the notes being typed.
            Vista::Laminas(v) => {
                let notas = Arc::new((0..v.num()).map(|i| v.notas_de(i)).collect());
                (Clase::Laminas, Some(Arc::new(v.todas(&mut self.fuentes))), notas, v.actual, None, None)
            }
            Vista::Word(v) => {
                let notas = Arc::<Vec<String>>::default();
                (if v.laminas.is_some() { Clase::Laminas } else { Clase::Texto }, Some(Arc::new(v.paginas.clone())), notas, v.pagina_actual(), v.paginas_elegidas(), None)
            }
            Vista::Hoja(v) => {
                let sel = v.seleccion().map(|s| s.0).filter(|r| r.f0 != r.f1 || r.c0 != r.c1);
                (Clase::Hoja, None, Arc::default(), 0, None, Some((v.libro.clone(), p.editor.is_some(), v.idx, sel)))
            }
            _ => return,
        };
        let p = &self.pestanas[self.actual];
        let titulo = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0).to_string();
        let (pestana, ruta, editado) = (p.id, p.ruta.clone(), matches!(&p.vista, Vista::Word(v) if v.con_editor()));
        self.imp.sig += 1;
        let sello = self.imp.sig;
        let mut filas = vec![];
        if modo == Modo::Imprimir {
            filas.extend([Fila::Impresora, Fila::Copias]);
        }
        match clase {
            Clase::Hoja => filas.push(Fila::Que),
            Clase::Laminas => filas.push(Fila::Contenido),
            Clase::Texto => {}
        }
        filas.push(Fila::Paginas);
        if modo == Modo::Imprimir {
            filas.extend([Fila::Caras, Fila::Orientacion, Fila::Papel, Fila::PorHoja]);
        } else {
            filas.extend([Fila::Imagenes, Fila::Resolucion, Fila::Marcadores, Fila::Enlaces]);
            if clase != Clase::Laminas {
                filas.push(Fila::Comentarios);
            }
            filas.extend([Fila::Titulo, Fila::Autor, Fila::Asunto]);
        }
        let alcances = match clase {
            Clase::Texto if elegidas_doc.is_some() => vec![Alcance::Todas, Alcance::Actual, Alcance::Seleccion, Alcance::Intervalo],
            Clase::Texto | Clase::Laminas => vec![Alcance::Todas, Alcance::Actual, Alcance::Intervalo],
            Clase::Hoja => vec![Alcance::Todas, Alcance::Intervalo],
        };
        let primera = fuente.as_ref().and_then(|f| f.first()).map(|g| (g.ancho, g.alto));
        let natural = primera.is_some_and(|(w, h)| w > h);
        let (calidad, ppp, marcadores, enlaces, comentarios) = self.imp.recuerdo.unwrap_or((0, 300, true, true, false));
        let mut d = Dialogo {
            modo,
            clase,
            pestana,
            sello,
            filas,
            foco: 0,
            impresoras: None,
            impresora: 0,
            copias: 1,
            copias_tecleadas: false,
            intercaladas: true,
            // Printing: the sheet in view; exporting: the whole workbook, as before.
            que: if modo == Modo::Imprimir { 0 } else { 2 },
            contenido: Contenido::Paginas,
            alcances,
            alcance: Alcance::Todas,
            intervalo: Campo::default(),
            caras: Caras::Una,
            apaisado: natural,
            natural,
            papel: primera.map_or(Papel::A4, |(w, h)| Papel::de(w, h)),
            por_hoja: 1,
            calidad: calidad.min(CALIDADES.len() - 1),
            ppp,
            marcadores,
            enlaces,
            comentarios,
            titulo: Campo::nuevo(&titulo),
            autor: Campo::default(),
            asunto: Campo::default(),
            fuente,
            hojas: vec![],
            notas,
            actual,
            elegidas_doc,
            libro,
            // Unique across dialogs: late results from a closed one are ignored.
            pide_paginas: sello << 20,
            esquema: None,
            error: None,
            plan: None,
            gen: sello << 20,
            vigente: Arc::new(AtomicU64::new(sello << 20)),
            trabajador: None,
            hechas: HashMap::new(),
            pedidas: HashSet::new(),
            desde: 0.,
            alto_previa: 0.,
        };
        if d.clase == Clase::Hoja && d.libro.as_ref().is_some_and(|l| l.3.is_some()) && modo == Modo::Imprimir {
            // With several cells selected, LibreOffice offers to print the selection.
            d.que = 1;
        }
        let em = self.emisor.clone();
        if modo == Modo::Imprimir {
            let prog = self.imp.programas.clone();
            let e = em.clone();
            std::thread::spawn(move || e(Evento::Imprenta(Aviso::Impresoras(sello, prog.impresoras()))));
            d.trabajador = trabajador(em.clone(), d.vigente.clone());
            self.pedir_paginas(&mut d);
        } else if clase == Clase::Texto && !editado && (d.marcadores || d.enlaces) {
            // Headings are found while the user picks options.
            std::thread::spawn(move || {
                let r = catch_unwind(AssertUnwindSafe(|| std::fs::read(&ruta).map_err(|e| e.to_string()).and_then(super::esquema::de_archivo)));
                em(Evento::Imprenta(Aviso::Esquema(sello, r.ok().and_then(Result::ok).unwrap_or_default())));
            });
        }
        d.rehacer();
        (self.menu, self.ayuda, self.foco) = (None, None, None);
        self.imp.dialogo = Some(Box::new(d));
    }
    /// For a workbook, preview pages are built in another thread.
    fn pedir_paginas(&self, d: &mut Dialogo) {
        let Some((libro, editado, idx, sel)) = d.libro.clone() else { return };
        d.pide_paginas += 1;
        d.fuente = None;
        let (n, em, archivo) = (d.pide_paginas, self.emisor.clone(), self.pestanas.get(self.actual).map(|p| p.titulo.clone()).unwrap_or_default());
        let hojas: Vec<usize> = match d.que {
            2 => (0..libro.hojas.len()).filter(|i| !libro.hojas[*i].oculta).collect(),
            _ => vec![idx],
        };
        let solo = if d.que == 1 { sel } else { None };
        std::thread::spawn(move || {
            let nombres: Vec<String> = libro.hojas.iter().map(|h| h.nombre.clone()).collect();
            let r = catch_unwind(AssertUnwindSafe(|| VistaHoja::paginas_con(libro, editado, &hojas, &archivo, &mut Fuentes::default(), &AtomicBool::new(false), solo)));
            let (p, _, primeras) = r.unwrap_or_default();
            let h = primeras.into_iter().filter_map(|(i, k)| Some((nombres.get(i)?.clone(), k))).collect();
            em(Evento::Imprenta(Aviso::Paginas(n, Arc::new(p), h)));
        });
    }
    pub(super) fn aviso_imprimir(&mut self, a: Aviso) {
        if let Aviso::Impreso(id, r) = a {
            let Some(p) = self.pestanas.iter_mut().find(|p| p.id == id) else { return };
            p.conversion = None;
            p.nota = Some(match r {
                Ok((_, cortado, Some((imp, trabajo)))) => {
                    let resto = if cortado { " (solo las primeras 3000 páginas)" } else { "" };
                    let t = if trabajo.is_empty() { String::new() } else { trf!(" (trabajo {})", trabajo) };
                    trf!("Enviado a {}{}{}", imp, t, crate::idioma::tr(resto))
                }
                Ok(_) => "Enviado a la impresora".into(),
                Err(e) => trf!("No se ha impreso: {}", e),
            });
            return;
        }
        let Some(d) = self.imp.dialogo.as_mut() else { return };
        match a {
            Aviso::Impresoras(s, i) if s == d.sello => {
                d.impresora = 0;
                d.impresoras = Some(i);
            }
            Aviso::Paginas(n, p, h) if n == d.pide_paginas => {
                if d.clase == Clase::Hoja && d.fuente.is_none() {
                    if let Some(g) = p.first() {
                        (d.natural, d.apaisado, d.papel) = (g.ancho > g.alto, g.ancho > g.alto, Papel::de(g.ancho, g.alto));
                    }
                    (d.fuente, d.hojas) = (Some(p), h);
                    d.rehacer();
                }
            }
            Aviso::Esquema(s, e) if s == d.sello => d.esquema = Some(e),
            Aviso::Miniatura(g, i, px, b) if g == d.gen => {
                d.pedidas.remove(&(i, px));
                d.hechas.insert(i, (px, b));
            }
            _ => {}
        }
    }
    pub(super) fn campo_imprimir(&mut self, k: u8) -> Option<&mut Campo> {
        self.imp.dialogo.as_mut()?.campo(k)
    }
    /// A dialog field was clicked.
    pub(super) fn enfocar_imprimir(&mut self, k: u8) {
        let Some(d) = self.imp.dialogo.as_mut() else { return };
        if let Some(i) = d.filas.iter().position(|f| Dialogo::campo_de(*f) == Some(k)) {
            d.foco = i;
        }
        if k == 0 && d.alcance != Alcance::Intervalo {
            d.alcance = Alcance::Intervalo;
            d.rehacer();
        }
    }
    pub(super) fn pegar_imprimir(&mut self, s: &str) -> bool {
        let Some(d) = self.imp.dialogo.as_mut() else { return false };
        let f = d.fila();
        if let Some(c) = Dialogo::campo_de(f).and_then(|k| d.campo(k)) {
            c.insertar(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(300).collect::<String>());
            if f == Fila::Paginas {
                d.alcance = Alcance::Intervalo;
                d.rehacer();
            }
        }
        true
    }
    pub(super) fn rueda_imprimir(&mut self, dy: f64) {
        if let Some(d) = self.imp.dialogo.as_mut() {
            d.desde = (d.desde + dy as f32 * 0.6).clamp(0., d.alto_previa.max(0.));
        }
    }
    fn cerrar_imprimir(&mut self) {
        if let Some(d) = self.imp.dialogo.take() {
            self.imp.recuerdo = Some((d.calidad, d.ppp, d.marcadores, d.enlaces, d.comentarios));
        }
        self.pintor.vaciar_imagenes();
    }
    pub(super) fn pulsar_impresion(&mut self, p: Pulsa) -> Option<Orden2> {
        let d = self.imp.dialogo.as_mut()?;
        match p {
            Pulsa::Nada => {}
            Pulsa::Cancelar => self.cerrar_imprimir(),
            Pulsa::Opcion(f, i) => {
                let fila = *d.filas.get(f as usize)?;
                d.foco = f as usize;
                // Clicking the row outside its options only focuses it.
                if i == u8::MAX {
                    return None;
                }
                let antes = d.que;
                if d.poner(fila, i as usize) {
                    if fila == Fila::Que && d.que != antes {
                        self.recalcular_libro();
                    }
                    if let Some(d) = self.imp.dialogo.as_mut() {
                        d.rehacer();
                    }
                }
            }
            Pulsa::Marcar(f) => {
                let fila = *d.filas.get(f as usize)?;
                d.foco = f as usize;
                if let Some(m) = d.marca(fila) {
                    *m = !*m;
                }
            }
            Pulsa::Paso(f, s) => {
                let fila = *d.filas.get(f as usize)?;
                d.foco = f as usize;
                match fila {
                    Fila::Copias => d.copias = (d.copias as i64 + s as i64).clamp(1, 999) as u32,
                    Fila::Impresora => {
                        let n = d.impresoras.as_ref().map_or(0, |i| i.lista.len());
                        if n > 0 {
                            d.impresora = (d.impresora as i64 + s as i64).rem_euclid(n as i64) as usize;
                        }
                    }
                    _ => {}
                }
            }
            Pulsa::Intercaladas => d.intercaladas = !d.intercaladas,
            Pulsa::Aceptar => return self.aceptar_imprimir(false),
            Pulsa::Visor => return self.aceptar_imprimir(true),
        }
        None
    }
    fn recalcular_libro(&mut self) {
        let Some(mut d) = self.imp.dialogo.take() else { return };
        self.pedir_paginas(&mut d);
        self.imp.dialogo = Some(d);
    }
    /// Does what was chosen. `visor`: open the PDF instead of sending it to the printer.
    fn aceptar_imprimir(&mut self, visor: bool) -> Option<Orden2> {
        let d = self.imp.dialogo.as_ref()?;
        if self.pestanas.get(self.actual).is_none_or(|p| p.id != d.pestana) {
            self.cerrar_imprimir();
            return None;
        }
        // A mistyped range is reported without closing.
        if d.alcance == Alcance::Intervalo && d.total_origen().is_some() {
            if let Err(e) = d.elegidas() {
                let d = self.imp.dialogo.as_mut()?;
                d.error = Some(e);
                d.foco = d.filas.iter().position(|f| *f == Fila::Paginas).unwrap_or(0);
                return None;
            }
        }
        let impresora = d.impresoras.as_ref().and_then(|i| i.lista.get(d.impresora)).map(|i| i.nombre.clone());
        let destino = match (d.modo, impresora) {
            (Modo::Pdf, _) => Destino::Visor,
            (Modo::Imprimir, Some(imp)) if !visor => Destino::Impresora(
                Envio {
                    impresora: imp,
                    copias: d.copias,
                    intercaladas: d.intercaladas,
                    caras: d.caras,
                    // Notes pages and handouts come out portrait whatever the slides are.
                    apaisado: (d.apaisado != (d.natural && d.contenido == Contenido::Paginas)).then_some(d.apaisado),
                    papel: d.papel,
                    por_hoja: d.por_hoja,
                    titulo: self.pestanas[self.actual].titulo.clone(),
                },
                self.imp.programas.clone(),
            ),
            // No printers (yet): open it in the viewer.
            (Modo::Imprimir, _) => Destino::Visor,
        };
        let t = self.trabajo_de(d, destino)?;
        let (modo, pestana) = (d.modo, d.pestana);
        self.cerrar_imprimir();
        if modo == Modo::Pdf {
            self.imp.pendiente = Some((pestana, t));
            return self.elegir_pdf();
        }
        self.hacer_trabajo(t);
        None
    }
    fn trabajo_de(&self, d: &Dialogo, destino: Destino) -> Option<Trabajo> {
        let p = self.pestanas.get(self.actual)?;
        let origen = match (&d.fuente, &d.libro) {
            (Some(f), _) => Origen::Paginas(f.clone(), d.hojas.clone()),
            (None, Some((libro, editado, idx, sel))) => {
                let hojas = if d.que == 2 { (0..libro.hojas.len()).filter(|i| !libro.hojas[*i].oculta).collect() } else { vec![*idx] };
                Origen::Libro { libro: libro.clone(), editado: *editado, hojas, solo: if d.que == 1 { *sel } else { None } }
            }
            _ => return None,
        };
        let eleccion = match d.alcance {
            Alcance::Todas => Eleccion::Todas,
            Alcance::Intervalo => Eleccion::Intervalo(d.intervalo.texto.clone()),
            _ => Eleccion::Lista(d.elegidas().unwrap_or_default()),
        };
        let pdf_ = d.modo == Modo::Pdf;
        let marcas = match d.clase {
            // Headings also give the targets of the index links.
            Clase::Texto if pdf_ && (d.marcadores || d.enlaces) => {
                let editado: Vec<(u32, String)> = match &p.vista {
                    Vista::Word(v) => v.documento().map(|doc| {
                        let mut t = vec![];
                        for s in &doc.secciones {
                            documento::parrafos(&s.bloques, &mut |x| {
                                if x.id != 0 && !x.prop.estilo.is_empty() {
                                    t.push((x.id, x.prop.estilo.clone()));
                                }
                            });
                        }
                        t
                    }),
                    _ => None,
                }
                .unwrap_or_default();
                let listo = if editado.is_empty() { d.esquema.clone() } else { None };
                Marcas::Texto(listo, Some(p.ruta.clone()), editado)
            }
            _ if !pdf_ || !d.marcadores => Marcas::Ninguna,
            Clase::Hoja => Marcas::Hojas,
            Clase::Laminas => Marcas::Laminas,
            Clase::Texto => Marcas::Ninguna,
        };
        let mut op = pdf::Opciones::con_titulo(d.titulo.texto.trim());
        if pdf_ {
            op.autor = d.autor.texto.trim().into();
            op.asunto = d.asunto.texto.trim().into();
            op.enlaces = d.enlaces;
            op.imagenes = pdf::Imagenes { calidad: CALIDADES[d.calidad].map_or(pdf::Calidad::SinPerdidas, pdf::Calidad::Jpeg), ppp: d.ppp };
        }
        Some(Trabajo { origen, eleccion, contenido: d.contenido, notas: d.notas.clone(), marcas, comentarios: pdf_ && d.comentarios, marcadores: pdf_ && d.marcadores, op, destino })
    }

    pub(super) fn tecla_imprimir(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        let d = self.imp.dialogo.as_mut()?;
        let fila = d.fila();
        let n = d.filas.len();
        match k {
            Tecla::Esc => self.cerrar_imprimir(),
            Tecla::Intro => return self.aceptar_imprimir(false),
            Tecla::Tab if m.mayus => d.foco = (d.foco + n - 1) % n,
            Tecla::Tab | Tecla::Aba => d.foco = (d.foco + 1) % n,
            Tecla::Arr => d.foco = (d.foco + n - 1) % n,
            Tecla::AvPag => d.desde = (d.desde + 300.).min(d.alto_previa),
            Tecla::RePag => d.desde = (d.desde - 300.).max(0.),
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                // On the pages row, arrows change the option and typing goes to the range.
                let al_campo = match fila {
                    Fila::Titulo | Fila::Autor | Fila::Asunto => true,
                    Fila::Paginas => !m.ctrl && (matches!(k, Tecla::Borrar | Tecla::Supr | Tecla::Inicio | Tecla::Fin) || texto.is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ',' | ';' | ' ')))),
                    _ => false,
                };
                if let Some(c) = Dialogo::campo_de(fila).filter(|_| al_campo) {
                    let f = d.campo(c)?;
                    let antes = f.texto.clone();
                    f.tecla(k, m, texto);
                    if c == 0 && (d.intervalo.texto != antes || d.alcance != Alcance::Intervalo) {
                        d.alcance = Alcance::Intervalo;
                        d.rehacer();
                    }
                    d.copias_tecleadas = false;
                    return None;
                }
                let i = d.foco as u8;
                let paso = match k {
                    Tecla::Izq => -1,
                    Tecla::Der => 1,
                    Tecla::Letra('+') => 1,
                    Tecla::Letra('-') => -1,
                    _ => 0,
                };
                if let Some((v, actual)) = d.opciones(fila).filter(|_| paso != 0) {
                    let j = (actual as i64 + paso).clamp(0, v.len() as i64 - 1) as u8;
                    return self.pulsar_impresion(Pulsa::Opcion(i, j));
                }
                match (fila, k, texto) {
                    (Fila::Impresora | Fila::Copias, _, _) if paso != 0 => return self.pulsar_impresion(Pulsa::Paso(i, paso as i8)),
                    (Fila::Copias, Tecla::Letra(' '), _) => d.intercaladas = !d.intercaladas,
                    (Fila::Copias, _, Some(t)) if t.len() == 1 && t.as_bytes()[0].is_ascii_digit() => {
                        let c = (t.as_bytes()[0] - b'0') as u32;
                        d.copias = if d.copias_tecleadas { (d.copias * 10 + c).min(999) } else { c }.max(1);
                        d.copias_tecleadas = true;
                        return None;
                    }
                    (_, Tecla::Letra(' '), _) if d.marca(fila).is_some() => return self.pulsar_impresion(Pulsa::Marcar(i)),
                    _ => {}
                }
            }
        }
        if let Some(d) = self.imp.dialogo.as_mut() {
            d.copias_tecleadas = false;
        }
        None
    }

    // ---------- Drawing ----------

    /// Text field: with caret and editing only when focused.
    #[allow(clippy::too_many_arguments)]
    fn campo_dialogo(&mut self, o: &mut Vec<Orden>, campo: &Campo, c: Caja, foco: bool, cual: Cual, cara: &Arc<dibujo::Cara>, t: &Tema) {
        if foco {
            let e = self.pintar_campo(o, campo, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], cara, 13., t.texto, t);
            self.escritos.push((cual, e));
        } else {
            o.push(Orden::Recorte { x: c[0], y: c[1], w: c[2] - 4., h: c[3] });
            self.rotulo_crudo(o, &campo.texto, c[0] + 6., c[1] + 12., 13., t.texto, false);
            o.push(Orden::FinRecorte);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn pastilla(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, si: bool, foco: bool, a: Accion, t: &Tema) -> f32 {
        let w = self.ancho(s, 13., false) + 18.;
        let c = [x, y, w, 24.];
        let encima = dentro(c, self.raton.0, self.raton.1);
        o.push(Orden::Rect { x, y, w, h: 24., color: if si { t.acento } else if encima { t.encima } else { t.campo } });
        o.extend(dibujo::marco(x, y, w, 24., 1., if si { t.acento } else { t.linea }));
        if si && foco {
            o.extend(dibujo::marco(x - 2., y - 2., w + 4., 28., 1.5, t.texto));
        }
        self.rotulo(o, s, x + 9., y + 12., 13., if si { 0xFFFFFF } else { t.texto }, false);
        self.zonas.push((c, a));
        w
    }
    pub(super) fn pintar_imprimir(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(mut d) = self.imp.dialogo.take() else { return };
        let previa = d.modo == Modo::Imprimir;
        let ancho = if previa { (IZQ + 360.).min(aw - 16.) } else { IZQ.min(aw - 16.) };
        let alto = (58. + d.filas.len() as f32 * FILA + 96.).min(ah - 16.).max(200.);
        let (x, y) = (((aw - ancho) / 2.).max(4.).round(), ((ah - alto) / 2.).max(4.).round());
        // Modal: nothing outside can be clicked.
        self.zonas.push(([0., 0., aw, ah], Accion::Impresion(Pulsa::Nada)));
        o.push(Orden::Velo { x: 0., y: 0., w: aw, h: ah, color: 0, alfa: 0.3 });
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ancho, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ancho, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ancho, alto, 1., t.linea));
        self.zonas.push(([x, y, ancho, alto], Accion::Impresion(Pulsa::Nada)));
        let nombre = if previa { "Imprimir" } else { "Exportar como PDF" };
        self.rotulo(o, nombre, x + 16., y + 22., 17., t.texto, false);
        let cara = self.fuentes.buscar("Carlito", false, false);
        let izq = if previa { IZQ.min(ancho) } else { ancho };
        for (i, f) in d.filas.clone().into_iter().enumerate() {
            let fy = y + 48. + i as f32 * FILA;
            if fy + FILA > y + alto - 56. {
                break;
            }
            let foco = d.foco == i;
            if foco {
                o.push(Orden::Rect { x: x + 6., y: fy, w: izq - 12., h: FILA - 2., color: t.encima });
                o.push(Orden::Rect { x: x + 6., y: fy, w: 3., h: FILA - 2., color: t.acento });
            }
            let etiqueta = match f {
                Fila::Impresora => "Impresora",
                Fila::Copias => "Copias",
                Fila::Que => "Imprimir",
                Fila::Contenido => "Contenido",
                Fila::Paginas if d.clase == Clase::Laminas => "Diapositivas",
                Fila::Paginas => "Páginas",
                Fila::Caras => "Caras",
                Fila::Orientacion => "Orientación",
                Fila::Papel => "Papel",
                Fila::PorHoja => "Por hoja",
                Fila::Imagenes => "Imágenes",
                Fila::Resolucion => "Resolución",
                Fila::Marcadores | Fila::Enlaces | Fila::Comentarios => "",
                Fila::Titulo => "Título",
                Fila::Autor => "Autor",
                Fila::Asunto => "Asunto",
            };
            self.rotulo(o, etiqueta, x + 16., fy + FILA / 2. - 1., TAM, t.texto, false);
            let ox = x + ETIQUETA + 8.;
            let oy = fy + 3.;
            let fila = i as u8;
            self.zonas.push(([x + 6., fy, izq - 12., FILA - 2.], Accion::Impresion(Pulsa::Opcion(fila, u8::MAX))));
            if let Some((v, sel)) = d.opciones(f) {
                let mut xx = ox;
                for (j, s) in v.iter().enumerate() {
                    xx += self.pastilla(o, s, xx, oy, j == sel, foco, Accion::Impresion(Pulsa::Opcion(fila, j as u8)), t) + 4.;
                }
                if f == Fila::Paginas {
                    // The range field, right of the last option.
                    let w = (x + izq - 16. - xx).max(60.);
                    let c = [xx, oy, w, 24.];
                    o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                    let activo = d.alcance == Alcance::Intervalo;
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if activo && foco { t.acento } else { t.linea }));
                    let campo = d.intervalo.clone();
                    if campo.texto.is_empty() && !(activo && foco) {
                        self.rotulo(o, "1-3, 5", c[0] + 6., c[1] + 12., 13., t.tenue, false);
                    } else {
                        self.campo_dialogo(o, &campo, c, activo && foco, Cual::Impresion(0), &cara, t);
                    }
                    self.zonas.push((c, Accion::Campo(Cual::Impresion(0))));
                }
                continue;
            }
            match f {
                Fila::Impresora => {
                    let (s, estado) = match &d.impresoras {
                        None => ("Buscando impresoras…".to_string(), None),
                        Some(i) if i.lista.is_empty() => (i.fallo.clone().map_or("No hay ninguna impresora".to_string(), |e| trf!("Sin impresoras: {}", e)), None),
                        Some(i) => {
                            let p = &i.lista[d.impresora.min(i.lista.len() - 1)];
                            let pred = if i.predeterminada.as_ref() == Some(&p.nombre) { crate::idioma::tr(" (predeterminada)") } else { "" };
                            (format!("{}{pred}", p.nombre), p.estado.clone())
                        }
                    };
                    let hay = d.impresoras.as_ref().is_some_and(|i| i.lista.len() > 1);
                    let mut xx = ox;
                    if hay {
                        xx += self.pastilla(o, "‹", xx, oy, false, false, Accion::Impresion(Pulsa::Paso(fila, -1)), t) + 4.;
                    }
                    let w = self.ancho(&s, TAM, false).min(izq - ETIQUETA - 120.);
                    self.recortado(o, &s, xx + 4., oy + 12., w + 2., TAM, t.texto);
                    xx += w + 12.;
                    if hay {
                        xx += self.pastilla(o, "›", xx, oy, false, false, Accion::Impresion(Pulsa::Paso(fila, 1)), t) + 4.;
                    }
                    if let Some(e) = estado {
                        self.rotulo(o, &e, xx + 6., oy + 12., 13., t.tenue, false);
                    }
                }
                Fila::Copias => {
                    let mut xx = ox;
                    xx += self.pastilla(o, "−", xx, oy, false, false, Accion::Impresion(Pulsa::Paso(fila, -1)), t) + 4.;
                    self.rotulo(o, &d.copias.to_string(), xx + 18., oy + 12., TAM, t.texto, true);
                    xx += 40.;
                    xx += self.pastilla(o, "+", xx, oy, false, false, Accion::Impresion(Pulsa::Paso(fila, 1)), t) + 18.;
                    self.pintar_marca(o, [xx, oy + 5., 14., 14.], d.intercaladas, t);
                    self.rotulo(o, "Intercaladas", xx + 20., oy + 12., 13., if d.copias > 1 { t.texto } else { t.tenue }, false);
                    self.zonas.push(([xx - 4., oy, 120., 24.], Accion::Impresion(Pulsa::Intercaladas)));
                }
                Fila::Marcadores | Fila::Enlaces | Fila::Comentarios => {
                    let s = match (f, d.clase) {
                        (Fila::Marcadores, Clase::Texto) => "Marcadores con los títulos",
                        (Fila::Marcadores, Clase::Hoja) => "Marcadores con las hojas",
                        (Fila::Marcadores, _) => "Marcadores con las diapositivas",
                        (Fila::Enlaces, _) => "Enlaces activos (web e índice)",
                        _ => "Comentarios como notas del PDF",
                    };
                    let si = d.marca(f).is_some_and(|m| *m);
                    self.pintar_marca(o, [x + 16., oy + 5., 14., 14.], si, t);
                    self.rotulo(o, s, x + 38., oy + 12., TAM, t.texto, false);
                    self.zonas.push(([x + 6., fy, izq - 12., FILA - 2.], Accion::Impresion(Pulsa::Marcar(fila))));
                }
                Fila::Titulo | Fila::Autor | Fila::Asunto => {
                    let k = Dialogo::campo_de(f).unwrap_or(1);
                    let c = [ox, oy, izq - ETIQUETA - 32., 24.];
                    o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
                    let campo = d.campo(k).cloned().unwrap_or_default();
                    self.campo_dialogo(o, &campo, c, foco, Cual::Impresion(k), &cara, t);
                    self.zonas.push((c, Accion::Campo(Cual::Impresion(k))));
                }
                _ => {}
            }
        }
        // Notice, and the buttons at the bottom.
        let yb = y + alto - 44.;
        let sin_impresora = previa && d.impresoras.as_ref().is_some_and(|i| i.lista.is_empty());
        let aviso = match (&d.error, sin_impresora) {
            (Some(e), _) if !e.is_empty() => Some((e.clone(), true)),
            (_, true) => Some(("No hay impresoras de CUPS: puedes abrirlo en el visor de PDF e imprimir desde ahí.".to_string(), false)),
            _ => None,
        };
        if let Some((s, error)) = aviso {
            if error {
                o.push(Orden::Rect { x: x + 12., y: yb - 28., w: izq - 24., h: 22., color: t.aviso });
            }
            self.recortado(o, &s, x + 18., yb - 17., izq - 36., 13., t.texto);
        }
        let principal = match d.modo {
            Modo::Pdf => "Exportar…",
            Modo::Imprimir if sin_impresora => "Abrir en el visor de PDF",
            Modo::Imprimir => "Imprimir",
        };
        let mut xb = x + 12.;
        let w = self.ancho(principal, TAM, true) + 28.;
        o.push(Orden::Rect { x: xb, y: yb, w, h: 30., color: t.acento });
        self.rotulo(o, principal, xb + 14., yb + 15., TAM, 0xFFFFFF, false);
        self.zonas.push(([xb, yb, w, 30.], Accion::Impresion(Pulsa::Aceptar)));
        xb += w + 8.;
        if previa && !sin_impresora {
            xb += self.boton(o, "Abrir en el visor", xb, yb, 30., Accion::Impresion(Pulsa::Visor), t) + 4.;
        }
        self.boton(o, "Cancelar", xb, yb, 30., Accion::Impresion(Pulsa::Cancelar), t);
        if previa && ancho > izq + 120. {
            self.pintar_previa(o, &mut d, [x + izq, y + 12., ancho - izq - 12., alto - 24.], t);
        }
        self.imp.dialogo = Some(d);
    }
    /// Thumbnails of the visible paper sheets; missing ones are requested from the thread.
    fn pintar_previa(&mut self, o: &mut Vec<Orden>, d: &mut Dialogo, c: Caja, t: &Tema) {
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.mesa });
        let n = d.hojas_papel();
        let titulo = match (&d.plan, d.fuente.is_some()) {
            (_, false) => "Preparando la vista previa…".to_string(),
            (None, _) => "Nada que imprimir".to_string(),
            (Some(_), _) if n == 1 => "1 hoja de papel".to_string(),
            _ => trf!("{} hojas de papel", n),
        };
        let copias = if d.copias > 1 { trf!(" × {} copias", d.copias) } else { String::new() };
        self.rotulo(o, &format!("{titulo}{copias}"), c[0] + 10., c[1] + 14., 13., t.tenue, false);
        let Some(plan) = d.plan.clone() else { return };
        let (hw, hh) = plan.hoja;
        let k = (LADO / hw).min(LADO / hh);
        let (tw, th) = ((hw * k).round(), (hh * k).round());
        let (paso_x, paso_y) = (LADO + 14., LADO + 26.);
        let cols = ((c[2] - 10.) / paso_x).floor().max(1.) as usize;
        let filas = n.div_ceil(cols);
        let arriba = c[1] + 30.;
        let visto = c[3] - 34.;
        d.alto_previa = (filas as f32 * paso_y - visto + 10.).max(0.);
        d.desde = d.desde.min(d.alto_previa);
        o.push(Orden::Recorte { x: c[0], y: arriba, w: c[2], h: visto });
        let primera = (d.desde / paso_y).floor() as usize;
        let ultima = (((d.desde + visto) / paso_y).ceil() as usize).min(filas);
        let px = ((tw * self.e).round().max(1.) as u32, (th * self.e).round().max(1.) as u32);
        let margen = (c[2] - cols as f32 * paso_x) / 2.;
        for f in primera..ultima {
            for col in 0..cols {
                let i = f * cols + col;
                if i >= n {
                    break;
                }
                let bx = c[0] + margen + col as f32 * paso_x + (paso_x - tw) / 2.;
                let by = arriba + f as f32 * paso_y - d.desde + (LADO - th) / 2. + 4.;
                o.push(Orden::Velo { x: bx + 2., y: by + 2., w: tw, h: th, color: 0, alfa: 0.2 });
                o.push(Orden::Rect { x: bx, y: by, w: tw, h: th, color: 0xFFFFFF });
                match d.hechas.get(&i).filter(|h| h.0 == px) {
                    Some((_, b)) => o.push(Orden::Imagen { x: bx, y: by, w: tw, h: th, datos: b.clone(), recorte: [0.; 4] }),
                    None => {
                        self.rotulo(o, "…", bx + tw / 2., by + th / 2., 14., 0x909090, true);
                        if d.pedidas.insert((i, px)) {
                            if let Some(tx) = &d.trabajador {
                                let _ = tx.send(Pedido { plan: plan.clone(), hoja: i, px });
                            }
                        }
                    }
                }
                o.extend(dibujo::marco(bx, by, tw, th, 1., t.borde_hoja));
                self.rotulo(o, &(i + 1).to_string(), bx + tw / 2., arriba + f as f32 * paso_y - d.desde + LADO + 14., 12., t.tenue, true);
            }
        }
        o.push(Orden::FinRecorte);
        // Do not hold memory for those no longer shown.
        if d.hechas.len() > 4 * cols * (ultima - primera + 2) {
            let (a, b) = (primera.saturating_sub(2) * cols, (ultima + 2) * cols);
            d.hechas.retain(|i, _| (a..b).contains(i));
        }
    }
}

#[cfg(all(test, unix))]
#[path = "pruebas_imprimir.rs"]
mod pruebas;
